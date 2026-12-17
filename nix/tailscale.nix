# Tailscale without root: tailscaled runs as a systemd user service in
# userspace networking mode, so no TUN device or system service is needed.
# The node can still be reached over the tailnet, which is all that is needed
# to expose the self-hosted services with `tailscale serve`. Outgoing
# connections from this machine to other tailnet nodes would need the SOCKS5
# or HTTP proxy of tailscaled, which is not configured here.
#
# First time setup: `tailscale up`, then enable HTTPS certificates for the
# tailnet in the admin console so that `tailscale serve` can use them.
{ config, lib, pkgs, ... }:

let
  cfg = config.dotfiles.tailscale;

  socket = "%t/tailscale/tailscaled.sock";

  # The CLI talks to /run/tailscale/tailscaled.sock by default, point it at
  # the socket of the user daemon instead.
  cli = pkgs.writeShellScriptBin "tailscale" ''
    exec ${pkgs.tailscale}/bin/tailscale \
      --socket="''${XDG_RUNTIME_DIR:-/run/user/$(id -u)}/tailscale/tailscaled.sock" \
      "$@"
  '';

  serveScript = pkgs.writeShellScript "tailscale-serve" ''
    set -euo pipefail
    # `tailscale serve` needs a logged in node, fail until `tailscale up` has
    # been run so that systemd retries later.
    ${cli}/bin/tailscale status >/dev/null
    ${cli}/bin/tailscale serve reset
    ${lib.concatStringsSep "\n" (lib.mapAttrsToList (port: target: ''
      ${cli}/bin/tailscale serve --bg --https=${port} ${lib.escapeShellArg target}
    '') cfg.serve)}
  '';
in
{
  options.dotfiles.tailscale = {
    cli = lib.mkOption {
      type = lib.types.package;
      default = cli;
      readOnly = true;
      description = "The tailscale CLI wrapper that talks to the user daemon.";
    };

    serve = lib.mkOption {
      type = lib.types.attrsOf lib.types.str;
      default = { };
      example = { "443" = "http://127.0.0.1:8080"; };
      description = ''
        HTTPS port on the tailnet to the local URL that it proxies to. Only
        443, 8443 and 10000 are allowed by tailscale.
      '';
    };
  };

  config = {
    home.packages = [ cli ];

    systemd.user.services.tailscaled = {
      Unit = {
        Description = "Tailscale node agent (userspace networking)";
        After = [ "network-online.target" ];
      };
      Service = {
        ExecStart = lib.concatStringsSep " " [
          "${pkgs.tailscale}/bin/tailscaled"
          "--tun=userspace-networking"
          "--statedir=%h/.local/state/tailscale"
          "--socket=${socket}"
        ];
        RuntimeDirectory = "tailscale";
        Restart = "on-failure";
      };
      Install.WantedBy = [ "default.target" ];
    };

    systemd.user.services.tailscale-serve = lib.mkIf (cfg.serve != { }) {
      Unit = {
        Description = "Expose the local services on the tailnet";
        After = [ "tailscaled.service" ];
        Requires = [ "tailscaled.service" ];
        # Keep retrying until the node is logged in.
        StartLimitIntervalSec = 0;
      };
      Service = {
        Type = "oneshot";
        RemainAfterExit = true;
        ExecStart = "${serveScript}";
        Restart = "on-failure";
        RestartSec = 30;
      };
      Install.WantedBy = [ "default.target" ];
    };
  };
}
