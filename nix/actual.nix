# Actual Budget server as a systemd user service, listening on localhost only
# and exposed on the tailnet over HTTPS (the web app needs a secure context).
{ config, lib, pkgs, ... }:

let
  port = 5006;
  dataDir = "${config.xdg.dataHome}/actual";

  # See https://actualbudget.org/docs/config/
  configFile = (pkgs.formats.json { }).generate "actual-config.json" {
    hostname = "127.0.0.1";
    inherit port dataDir;
    serverFiles = "${dataDir}/server-files";
    userFiles = "${dataDir}/user-files";
  };
in
{
  dotfiles.tailscale.serve."8443" = "http://127.0.0.1:${toString port}";

  systemd.user.tmpfiles.rules = [
    "d ${dataDir} 0700 - - -"
    "d ${dataDir}/server-files 0700 - - -"
    "d ${dataDir}/user-files 0700 - - -"
  ];

  systemd.user.services.actual = {
    Unit = {
      Description = "Actual server, a local-first personal finance app";
      After = [ "systemd-tmpfiles-setup.service" ];
    };
    Service = {
      Environment = [ "ACTUAL_CONFIG_PATH=${configFile}" ];
      ExecStart = lib.getExe pkgs.actual-server;
      WorkingDirectory = dataDir;
      Restart = "on-failure";
    };
    Install.WantedBy = [ "default.target" ];
  };
}
