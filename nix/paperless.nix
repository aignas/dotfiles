# paperless-ngx as systemd user services, modelled after the NixOS module
# (nixos/modules/services/misc/paperless.nix) but without the system users,
# nginx and postgresql. It uses sqlite and a private redis on a unix socket,
# listens on localhost only and is exposed on the tailnet over HTTPS.
#
# Create the admin user with `paperless-manage createsuperuser`. Documents
# dropped into ~/docs/paperless-inbox are consumed automatically.
{ config, lib, pkgs, ... }:

let
  pkg = pkgs.paperless-ngx;
  pythonPkgs = pkg.python.pkgs;
  port = 28981;

  dataDir = "${config.xdg.dataHome}/paperless";
  mediaDir = "${dataDir}/media";
  consumptionDir = "${config.xdg.userDirs.documents}/paperless-inbox";
  secretKeyFile = "${dataDir}/secret-key.env";
  redisSocket = "%t/paperless-redis/redis.sock";

  env = {
    PAPERLESS_DATA_DIR = dataDir;
    PAPERLESS_MEDIA_ROOT = mediaDir;
    PAPERLESS_CONSUMPTION_DIR = consumptionDir;
    PAPERLESS_REDIS = "unix://${redisSocket}";
    PAPERLESS_TIME_ZONE = "Asia/Tokyo";
    PAPERLESS_THUMBNAIL_FONT_NAME = "${pkgs.liberation_ttf}/share/fonts/truetype/LiberationSerif-Regular.ttf";
    TIKTOKEN_CACHE_DIR = pkg.tiktokenCacheDir;
    GRANIAN_HOST = "127.0.0.1";
    GRANIAN_PORT = toString port;
    GRANIAN_WORKERS_KILL_TIMEOUT = "60";
    # django-allauth uses requests, which does not use the system CA bundle.
    REQUESTS_CA_BUNDLE = "${pkgs.cacert}/etc/ssl/certs/ca-bundle.crt";
  };

  environment = lib.mapAttrsToList (k: v: "${k}=${v}") env;

  serviceConfig = {
    Environment = environment;
    EnvironmentFile = secretKeyFile;
    WorkingDirectory = dataDir;
    Restart = "on-failure";
  };

  # Everything except the scheduler and the secret key runs only while the
  # scheduler does, as it runs the migrations before starting.
  boundUnit = description: {
    Description = description;
    BindsTo = [ "paperless-scheduler.service" ];
    After = [ "paperless-scheduler.service" ];
  };

  # Same as the NixOS paperless-manage, i.e. the paperless `manage.py`.
  manage = pkgs.writeShellScriptBin "paperless-manage" ''
    set -o allexport
    ${lib.toShellVars (removeAttrs env [ "PAPERLESS_REDIS" ])}
    PAPERLESS_REDIS="unix://''${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/paperless-redis/redis.sock"
    source ${lib.escapeShellArg secretKeyFile}
    set +o allexport
    cd ${lib.escapeShellArg dataDir}
    exec ${lib.getExe pkg} "$@"
  '';

  secretKeyScript = pkgs.writeShellScript "paperless-secret-key" ''
    set -euo pipefail
    if [[ ! -e '${secretKeyFile}' ]]; then
      umask 077
      key=$(${pkgs.coreutils}/bin/tr -dc A-Za-z0-9 < /dev/urandom | ${pkgs.coreutils}/bin/head -c64)
      printf 'PAPERLESS_SECRET_KEY=%s\n' "$key" > '${secretKeyFile}'
    fi
  '';

  migrateScript = pkgs.writeShellScript "paperless-migrate" ''
    set -euo pipefail
    # Auto-migrate on first run or if the package has changed.
    versionFile='${dataDir}/src-version'
    version=$(cat "$versionFile" 2>/dev/null || echo 0)
    if [[ $version != ${pkg.version} ]]; then
      ${lib.getExe pkg} migrate
      echo ${pkg.version} > "$versionFile"
    fi
    ${lib.getExe pkg} document_index reindex --if-needed --no-progress-bar
  '';

  # PAPERLESS_URL is needed for CSRF checks when accessed through `tailscale
  # serve`. Use the MagicDNS name of this node if it is logged in.
  webScript = pkgs.writeShellScript "paperless-web" ''
    dns=$(${config.dotfiles.tailscale.cli}/bin/tailscale status --json 2>/dev/null \
      | ${lib.getExe pkgs.jq} -r '.Self.DNSName // empty' || true)
    if [[ -n $dns ]]; then
      export PAPERLESS_URL="https://''${dns%.}"
    fi
    exec ${lib.getExe pythonPkgs.granian} --interface asginl --ws paperless.asgi:application
  '';
in
{
  home.packages = [ manage ];

  dotfiles.tailscale.serve."443" = "http://127.0.0.1:${toString port}";

  systemd.user.tmpfiles.rules = [
    "d ${dataDir} 0700 - - -"
    # The tantivy backend does not create its index dir on demand.
    "d ${dataDir}/index 0700 - - -"
    "d ${dataDir}/redis 0700 - - -"
    "d ${mediaDir} 0700 - - -"
    "d ${consumptionDir} 0700 - - -"
  ];

  systemd.user.services = {
    paperless-redis = {
      Unit.Description = "Redis for paperless";
      Service = {
        ExecStart = lib.concatStringsSep " " [
          "${pkgs.redis}/bin/redis-server"
          "--port 0"
          "--unixsocket ${redisSocket}"
          "--unixsocketperm 600"
          "--dir ${dataDir}/redis"
        ];
        RuntimeDirectory = "paperless-redis";
        Restart = "on-failure";
      };
    };

    paperless-secret-key = {
      Unit.Description = "Paperless secret key generator";
      Service = {
        Type = "oneshot";
        RemainAfterExit = true;
        ExecStart = "${secretKeyScript}";
      };
    };

    paperless-scheduler = {
      Unit = {
        Description = "Paperless Celery Beat";
        Requires = [ "paperless-secret-key.service" "paperless-redis.service" ];
        After = [ "paperless-secret-key.service" "paperless-redis.service" "systemd-tmpfiles-setup.service" ];
        Wants = [ "paperless-consumer.service" "paperless-task-queue.service" "paperless-web.service" ];
      };
      Service = serviceConfig // {
        ExecStartPre = "${migrateScript}";
        ExecStart = "${pkg}/bin/celery --app paperless beat --loglevel INFO";
        # Migrations can take a while after an upgrade.
        TimeoutStartSec = "15min";
      };
      Install.WantedBy = [ "default.target" ];
    };

    paperless-task-queue = {
      Unit = boundUnit "Paperless Celery Workers";
      Service = serviceConfig // {
        ExecStart = "${pkg}/bin/celery --app paperless worker --loglevel INFO";
      };
    };

    paperless-consumer = {
      Unit = boundUnit "Paperless document consumer";
      Service = serviceConfig // {
        ExecStart = "${lib.getExe pkg} document_consumer";
      };
    };

    paperless-web = {
      Unit = boundUnit "Paperless web server";
      Service = serviceConfig // {
        Environment = environment ++ [
          "PYTHONPATH=${pythonPkgs.makePythonPath pkg.passthru.dependencies}:${pkg}/lib/paperless-ngx/src"
        ];
        ExecStart = "${webScript}";
        LimitNOFILE = 65536;
      };
    };
  };
}
