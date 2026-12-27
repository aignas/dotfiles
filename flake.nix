{
  description = "aignas' dotfiles managed with home-manager";

  inputs = {
    nixpkgs.url = "github:NixOS/nixpkgs/nixpkgs-unstable";
    home-manager = {
      url = "github:nix-community/home-manager";
      inputs.nixpkgs.follows = "nixpkgs";
    };
    # Up to date builds of the coding agents. Its nixpkgs is not overridden so
    # that the binaries from cache.numtide.com, see script/nix-system.conf,
    # match and nothing has to be built locally.
    llm-agents.url = "github:numtide/llm-agents.nix";
  };

  outputs = { self, nixpkgs, home-manager, llm-agents }:
    let
      system = "x86_64-linux";
      pkgs = nixpkgs.legacyPackages.${system};
      mkHome = module: home-manager.lib.homeManagerConfiguration {
        inherit pkgs;
        extraSpecialArgs = {
          llm-agents = llm-agents.packages.${system};
        };
        modules = [
          module
          ./nix/internal.nix
          {
            # bin/renix collects garbage on every run. Keep what the next
            # switch needs reachable from the current generation, so that it
            # neither refetches the nixpkgs source nor the stdenv for the
            # trivial local builds. Older inputs are still collected.
            home.extraDependencies = [
              nixpkgs
              home-manager
              pkgs.stdenvNoCC
            ];
          }
        ];
      };
    in
    {
      # `home-manager switch --flake .` picks the configuration that is named
      # after the current user, so each machine flavour is keyed by username.
      homeConfigurations = {
        "aignas" = mkHome ./nix/linux.nix;
        "ignas-anikevicius" = mkHome ./nix/ubuntu.nix;
      };

      packages.${system} = {
        # Single command bootstrap of a new machine:
        #   nix run github:aignas/dotfiles
        # Clones the repo, links it to ~/.dotfiles and hands over to
        # script/bootstrap from the clone, which applies the configuration.
        default = pkgs.writeShellApplication {
          name = "dotfiles-bootstrap";
          runtimeInputs = [ pkgs.git ];
          text = builtins.readFile ./script/nix-bootstrap.sh;
        };

        # The home-manager CLI at the version pinned in flake.lock, so that it
        # can be used before it is installed into the profile:
        #   nix run .#home-manager -- switch --flake .
        home-manager = home-manager.packages.${system}.default;

        # The wallpaper changer, also installed by nix/sway.nix.
        starscape = pkgs.callPackage ./nix/starscape.nix { };
      };

      apps.${system}.default = {
        type = "app";
        program = "${self.packages.${system}.default}/bin/dotfiles-bootstrap";
        meta.description = "Clone the dotfiles and apply them to this machine";
      };

      formatter.${system} = pkgs.nixpkgs-fmt;
    };
}
