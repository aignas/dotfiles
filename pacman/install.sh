#!/bin/bash
set -e

cd "$(dirname "$0")/.."
# shellcheck source=/dev/null
source script/logging.sh

type pacman >/dev/null || exit 0

_install() {
    local pkgs=(
        adobe-source-han-serif-jp-fonts
        base-devel
        docker
        ipa-fonts
        nix
        otf-ipaexfont
        python-pillow # required for qmk
        rsync
        rustup
        ttf-sazanami
        xdg-utils
        zsh
    )

    # Laptop powersaving
    pkgs+=(
        tlp
        smartmontools
        ethtool
    )

    # Sway
    pkgs+=(
        bemenu-wayland
        blueman
        brightnessctl
        fcitx5-im
        fcitx5-mozc
        gammastep
        gnome-keyring
        grim
        kanshi
        mako
        nsxiv
        pamixer
        playerctl
        python-tldextract
        qutebrowser
        slurp
        spotifyd
        sway
        swaybg
        swayidle
        swaylock
        ttf-font-awesome
        noto-fonts
        noto-fonts-cjk
        ttf-liberation
        waybar
        wev
        wl-clipboard
        xdg-desktop-portal
        xdg-desktop-portal-gtk
        xdg-desktop-portal-wlr
    )

    # Yubikey
    pkgs+=(
        yubikey-manager
        libfido2
        yubico-pam
    )

    # Photo
    pkgs+=(
        darktable
        imv
    )

    debug "pacman: install"
    sudo pacman -Syu --noconfirm
    sudo pacman -Sy --needed --noconfirm "${pkgs[@]}"
    ok "pacman: install"
}

_install
