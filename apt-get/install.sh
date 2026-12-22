#!/bin/bash
set -e

cd "$(dirname "$0")/.."
# shellcheck source=/dev/null
source script/logging.sh

type apt-get >/dev/null || exit 0

_install() {
    local pkgs=(
        zsh
        aerc
        tmux
    )

    # Laptop powersaving
    pkgs+=(
        # todo
    )

    # Steam
    pkgs+=(
    )

    # Sway
    pkgs+=(
        alacritty
        bemenu
        blueman
        brightnessctl
        fcitx5
        fcitx5-mozc
        fonts-font-awesome
        fonts-liberation2
        fonts-noto-cjk
        fonts-noto-mono
        grim
        kanshi
        mako-notifier
        playerctl
        pulseaudio-utils
        slurp
        sway
        swayidle
        swaylock
        wev
        wl-clipboard
        xdg-desktop-portal
        xdg-desktop-portal-gtk
        xdg-desktop-portal-wlr
    )

    # Yubikey
    pkgs+=(
    )

    # Photo
    pkgs+=(
        nsxiv
        imv
        darktable
    )

    debug "apt-get: install"
    sudo apt-get update
    sudo apt-get --yes upgrade
    sudo apt-get install "${pkgs[@]}"
    ok "apt-get: install"
}

_install
