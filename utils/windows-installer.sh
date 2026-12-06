#!/bin/bash

set -e

cd $(dirname ${0})

# ---------------------------------------------------------------------------------------------------------------------

BUILDDIR="${1}"
VERSION="${2}"

if [ -z "${BUILDDIR}" ] || [ -z "${VERSION}" ]; then
    echo "usage: ${0} <BUILDDIR> <VERSION>"
    exit 1
fi

if [ ! -d "${BUILDDIR}" ]; then
    echo "BUILDDIR does not exist"
    exit 1
fi

# ---------------------------------------------------------------------------------------------------------------------

INNOSETUP_VERSION="6.7.4"
INNOSETUP_URL="https://github.com/jrsoftware/issrc/releases/download/is-6_7_4/innosetup-${INNOSETUP_VERSION}.exe"

mkdir -p "${BUILDDIR}/innosetup-${INNOSETUP_VERSION}"

dlfile="${BUILDDIR}/innosetup-${INNOSETUP_VERSION}.exe"
pkgdir="$(realpath ${BUILDDIR}/innosetup-${INNOSETUP_VERSION})"
drivec="${pkgdir}/drive_c"
iscc="${drivec}/InnoSetup/ISCC.exe"

export WINEARCH=win64
export WINEDLLOVERRIDES="mscoree,mshtml="
export WINEPREFIX="${pkgdir}"

# ---------------------------------------------------------------------------------------------------------------------
# download and install innosetup

if [ ! -f "${dlfile}" ]; then
    curl -fsSL "${INNOSETUP_URL}" -o "${dlfile}"
fi

if [ ! -d "${drivec}" ]; then
    xvfb-run -a wineboot -u
fi

if [ ! -f "${drivec}/InnoSetup/ISCC.exe" ]; then
    xvfb-run -a wine "${dlfile}" /SP- /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /NOCANCEL /ALLUSERS /DIR=C:\\InnoSetup
fi

# ---------------------------------------------------------------------------------------------------------------------
# create innosetup installer

ls -al "${BUILDDIR}/bin"

sed \
    -e "s|@VERSION@|${VERSION}|g" \
    -e "s|@BINDIR@|Z:${BUILDDIR}/bin|g" \
    -e "s|@UTILSDIR@|Z:${PWD}|g" \
    inno/win64.iss > "${BUILDDIR}/win64.iss"

xvfb-run -a wine "${iscc}" "Z:${BUILDDIR}/win64.iss"

# ---------------------------------------------------------------------------------------------------------------------
