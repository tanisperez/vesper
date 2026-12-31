#!/bin/sh
# Installs the shell for one user, or removes it:
#
#   packaging/linux/install.sh BINARY PREFIX
#   packaging/linux/install.sh --uninstall PREFIX
#
# The desktop entry is not for the menus. In it the shell asks KWin for the list of windows, as the
# programs of KDE do, and KWin finds the entry by the full path of the program. KWin 6.8 also gave the
# list without it.
set -eu

here=$(dirname "$0")
prefix=${2:?usage: install.sh BINARY|--uninstall PREFIX}
program=$prefix/bin/vesper-shell
entry=$prefix/share/applications/codes.tanis.vesper.desktop

if [ "$1" = --uninstall ]; then
    rm -f "$program" "$entry"
    echo "Removed $program"
    exit
fi

# To a new file: a running program cannot be written over.
mkdir -p "$prefix/bin" "$prefix/share/applications"
install -m 755 "$1" "$program.new"
mv -f "$program.new" "$program"
sed "s|^Exec=.*|Exec=$program|" "$here/codes.tanis.vesper.desktop" >"$entry"
echo "Installed $program"
