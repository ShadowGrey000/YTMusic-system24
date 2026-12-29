#!/bin/sh
# Downloads the latest YT Music // system24 release into your home folder on macOS and Linux.
#   curl -fsSL https://raw.githubusercontent.com/ShadowGrey000/YTMusic-system24/main/install.sh | sh
# Browsers only let you add an unpacked extension by hand, so the first time it shows the clicks that are left.
# Running it again updates the files. Your settings are kept.
#   --uninstall      remove the folder
set -eu

repo=ShadowGrey000/YTMusic-system24
main() {
    releases=https://github.com/$repo/releases
    folder=$HOME/YTMusic-system24
    uninstall=''
    for option; do
        case $option in
            --uninstall) uninstall=1 ;;
            *) fail "Unknown option $option" ;;
        esac
    done
    start_ui

    current=$(version_of "$folder")
    if [ -e "$folder" ] || [ -L "$folder" ]; then
        if [ ! "$current" ] || [ -e "$folder/.git" ] || [ -L "$folder" ]; then
            fail "$folder was not made by this installer, so it was left alone. Move or rename it, then run this again."
        fi
    fi
    if [ "$uninstall" ]; then
        title 'Removing YT Music // system24'
        [ "$current" ] || { finish "Not installed in $folder."; return; }
        rm -rf "$folder"
        step 'Removed' "$folder"
        finish 'Done.' 'Open chrome://extensions and click Remove on the YT Music // system24 card.' 'Refresh YouTube Music.'
        return
    fi
    title 'YT Music // system24 setup'

    # The latest release redirects to its tag. A tag such as v1.2.0-r1 holds version 1.2.0.
    tag=$(curl -fsSLI -o /dev/null -w '%{url_effective}' "$releases/latest")
    tag=${tag##*/}
    case $tag in v[0-9]*) version=${tag#v} version=${version%-r*} ;; *) fail "No release found at $releases." ;; esac

    # Next to the folder, so the finished copy can be moved into place in one step.
    work=$(mktemp -d "$folder.new-XXXXXX")
    trap 'rm -rf "$work"' EXIT
    asset=YTMusic-system24-Extension-$tag.zip
    curl -fsSL "$releases/download/$tag/$asset" -o "$work/release.zip"
    step 'Download' "$asset, $(($(wc -c <"$work/release.zip") / 1024)) KB"
    expected=$(curl -fsSL "$releases/download/$tag/$asset.sha256" | cut -d ' ' -f 1)
    [ "$expected" ] && [ "$(sha256_of "$work/release.zip")" = "$expected" ] || fail 'The download does not match its checksum. Run this again.'
    step 'Checksum' 'verified'
    mkdir "$work/files"
    if command -v unzip >/dev/null; then
        unzip -q "$work/release.zip" -d "$work/files"
    elif command -v python3 >/dev/null; then
        python3 -I -m zipfile -e "$work/release.zip" "$work/files"
    else
        fail 'This needs unzip. Install it, then run this again.'
    fi
    new=$work/files
    [ "$(version_of "$new")" = "$version" ] || fail 'The download is not complete. Run this again.'
    [ ! "$current" ] || mv "$folder" "$work/old"
    if ! mv "$new" "$folder"; then
        [ ! "$current" ] || mv "$work/old" "$folder"
        exit 1
    fi
    step 'Files' "$folder"

    if [ "$current" ]; then
        finish "YT Music // system24 $version is ready. It was $current." \
            'Open chrome://extensions and click the reload icon on its card.' \
            'Refresh YouTube Music.'
    else
        finish "YT Music // system24 $version is ready to add to your browser" \
            'Open chrome://extensions (or edge://extensions) and turn on Developer mode.' \
            "Click Load unpacked and select $folder" \
            'Refresh YouTube Music.' \
            'Keep the folder: the browser loads the extension from it. Run the same command again to update.'
    fi
}

accent_rgb='255;92;92' accent_256=203
logo() {
    row '255;165;165' 217 '██╗   ██╗████████╗    ███╗   ███╗██╗   ██╗███████╗██╗ ██████╗'
    row '255;133;133' 210 '╚██╗ ██╔╝╚══██╔══╝    ████╗ ████║██║   ██║██╔════╝██║██╔════╝'
    row '255;105;105' 203 ' ╚████╔╝    ██║       ██╔████╔██║██║   ██║███████╗██║██║'
    row '235;85;85' 167 '  ╚██╔╝     ██║       ██║╚██╔╝██║██║   ██║╚════██║██║██║'
    row '194;70;70' 131 '   ██║      ██║       ██║ ╚═╝ ██║╚██████╔╝███████║██║╚██████╗'
    row '148;53;53' 95 '   ╚═╝      ╚═╝       ╚═╝     ╚═╝ ╚═════╝ ╚══════╝╚═╝ ╚═════╝'
}
# Colors and the logo need a terminal. Anything else gets plain lines.
start_ui() {
    fancy=''
    [ -t 1 ] && [ ! "${NO_COLOR:-}" ] && [ "${TERM:-dumb}" != dumb ] || return 0
    case ${LC_ALL:-${LC_CTYPE:-${LANG:-}}} in *[Uu][Tt][Ff]*) ;; *) return 0 ;; esac
    width=$(tput cols 2>/dev/null) || width=80
    [ "$width" -ge 60 ] || return 0
    fancy=1
    esc=$(printf '\033')
    bold="$esc[1m" off="$esc[0m"
    accent_on=$(tone "$accent_rgb" "$accent_256")
    dim=$(tone '128;134;139' 245)
}
# Terminal on older macOS versions has only 256 colors.
tone() {
    case ${COLORTERM:-} in truecolor|24bit) printf '%s[38;2;%sm' "$esc" "$1" ;; *) printf '%s[38;5;%sm' "$esc" "$2" ;; esac
}
row() { printf '  %s%s%s\n' "$(tone "$1" "$2")" "$3" "$off"; }
title() {
    [ "$fancy" ] || { echo "$1"; return; }
    echo
    [ "$width" -lt 78 ] || { logo; echo; }
    printf '  %s●%s  %s%s%s\n' "$accent_on" "$off" "$bold" "$1" "$off"
}
gap() { printf '  %s│%s\n' "$accent_on" "$off"; }
step() {
    [ "$fancy" ] || { echo "  $1: $2"; return; }
    gap
    lead="├─●  $(printf '%-16s' "$1")"
    printf '%s\n' "$2" | fold -s -w $((width - 24)) | while IFS= read -r line; do
        printf '  %s%s%s%s%s%s\n' "$accent_on" "$lead" "$off" "$dim" "$line" "$off"
        lead='│                    '
    done
}
note() {
    [ "$fancy" ] || { echo "  $1"; return; }
    gap
    mark='!'
    printf '%s\n' "$1" | fold -s -w $((width - 9)) | while IFS= read -r line; do
        printf '  %s│ %s%s  %s\n' "$accent_on" "$mark" "$off" "$line"
        mark=' '
    done
}
# finish TEXT [STEP...] ends with numbered steps.
finish() {
    if [ "$fancy" ]; then gap; printf '  %s└─►  %s%s\n' "$accent_on" "$1" "$off"; else echo "  $1"; fi
    shift
    number=0
    for text; do
        number=$((number + 1))
        if [ ! "$fancy" ]; then echo "  $number. $text"; continue; fi
        lead="$number."
        printf '%s\n' "$text" | fold -s -w $((width - 12)) | while IFS= read -r line; do
            printf '       %s %s\n' "$lead" "$line"
            lead='  '
        done
    done
    echo
}
fail() { echo "$1" >&2; exit 1; }

sha256_of() {
    if command -v sha256sum >/dev/null; then sha256sum "$1"; else shasum -a 256 "$1"; fi | cut -d ' ' -f 1
}

# The version in a folder of this extension, or nothing for any other folder.
version_of() {
    [ -f "$1/manifest.json" ] || return 0
    grep -Eq '"name": *"YT Music // system24"' "$1/manifest.json" || return 0
    sed -n 's/.*"version": *"\([0-9.]*\)".*/\1/p' "$1/manifest.json" | head -n 1
}

# Called last, so an interrupted download of this script runs nothing.
main "$@"
