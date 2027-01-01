#!/bin/sh
# Installs the desktop for the whole computer, or removes it. It needs to be the administrator:
#
#   packaging/session/install.sh BINARIES PREFIX
#   packaging/session/install.sh --uninstall PREFIX
#
# Vesper then appears in the list of sessions of the login that the computer already has. The login of
# Vesper is left ready for greetd, but nothing here enables it, nor disables the one in use.
set -eu

here=$(dirname "$0")
prefix=${2:?usage: install.sh BINARIES|--uninstall PREFIX}
root=${DESTDIR:-}
bin=$root$prefix/bin
share=$root$prefix/share
units=$root/etc/systemd/user
login=$root/etc/greetd/vesper.toml
memory=$root/etc/tmpfiles.d/vesper.conf

if [ "$1" = --uninstall ]; then
    rm -f "$bin/vesper" "$bin/vesper-shell" "$share/wayland-sessions/vesper.desktop" \
        "$share/xdg-desktop-portal/vesper-portals.conf" "$units/vesper-session.target" "$login" "$memory"
    echo "Removed Vesper from $prefix"
    exit
fi

mkdir -p "$bin" "$share/wayland-sessions" "$share/xdg-desktop-portal" "$units" "$root/etc/greetd" \
    "$root/etc/tmpfiles.d"
# To new files: a running program cannot be written over.
for program in vesper vesper-shell; do
    install -m 755 "$1/$program" "$bin/$program.new"
    mv -f "$bin/$program.new" "$bin/$program"
done
sed "s#^\(Exec\|TryExec\)=.*#\1=$prefix/bin/vesper#" "$here/vesper.desktop" >"$share/wayland-sessions/vesper.desktop"
install -m 644 "$here/vesper-portals.conf" "$share/xdg-desktop-portal/vesper-portals.conf"
install -m 644 "$here/vesper-session.target" "$units/vesper-session.target"
sed "s|PREFIX|$prefix|" "$here/greetd.toml" >"$login"
install -m 644 "$here/tmpfiles.conf" "$memory"
echo "Installed Vesper in $prefix. It is in the list of sessions of the login."
echo "To use its own login too, see \"The login\" in README.md."

# Nothing is installed from here, as each system has its own way. A package is not made for this computer.
[ -n "$root" ] && exit
missing=
needs() {
    missing="$missing
  $1: $2"
}
portals=/usr/share/xdg-desktop-portal/portals
agent=/usr/lib/systemd/user/plasma-polkit-agent.service
if ldd "$bin/vesper" | grep -q "libseat.*not found"; then needs seatd "Vesper does not start without it"; fi
command -v greetd >/dev/null || needs greetd "only for the login of Vesper"
command -v Xwayland >/dev/null || needs xorg-xwayland "the X11 programs"
[ -e $portals/gtk.portal ] || [ -e $portals/kde.portal ] ||
    needs xdg-desktop-portal-gtk "the dialogs to choose a file"
[ -e $portals/wlr.portal ] || needs xdg-desktop-portal-wlr "sharing the screen"
[ -e $agent ] || needs polkit-kde-agent "asking for the password of the administrator"
if [ -n "$missing" ]; then
    echo "These packages are not installed. The names are the ones of Arch Linux:$missing"
fi
