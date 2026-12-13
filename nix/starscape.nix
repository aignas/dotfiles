# Sets a space telescope picture as the sway wallpaper, see ../starscape.
{ lib, rustPlatform }:

let
  root = ../starscape;
in
rustPlatform.buildRustPackage {
  pname = "starscape";
  version = "0.1.0";

  # Only the files that the build needs, so that the source, and with it the
  # package, only changes when the crate does. A plain ../starscape is a
  # subdirectory of the whole flake source and would change with every commit.
  src = lib.fileset.toSource {
    inherit root;
    fileset = lib.fileset.unions [
      (root + "/Cargo.toml")
      (root + "/Cargo.lock")
      (root + "/src")
    ];
  };
  cargoLock.lockFile = root + "/Cargo.lock";

  meta.mainProgram = "starscape";
}
