#!/usr/bin/env bash
# ==============================================================================
# Klip Unified Installer for Linux & macOS (Apple Silicon)
# Zero-friction setup: binary + SHA-256 check, PATH, autostart service, tray.
#
# Usage:
#   curl -fsSL https://raw.githubusercontent.com/Tribal-Chief-001/Klip/main/scripts/install.sh | bash
#   curl -fsSL https://raw.githubusercontent.com/Tribal-Chief-001/Klip/main/scripts/install.sh | bash -s -- --uninstall
#   ./scripts/install.sh [--version TAG] [--no-service] [--no-tray] [--uninstall] [--help]
# ==============================================================================
set -euo pipefail

REPO="Tribal-Chief-001/Klip"
DEFAULT_TAG="v0.13.0-alpha"
INSTALL_DIR="${HOME}/.local/bin"
KLIP_BIN="${INSTALL_DIR}/klip"

ACTION="install"
PINNED_VERSION=""
DO_SERVICE=1
DO_TRAY=1

_KLIP_TMP_BIN=""
_KLIP_TMP_SUM=""
cleanup() {
    [[ -n "${_KLIP_TMP_BIN}" ]] && rm -f "${_KLIP_TMP_BIN}" || true
    [[ -n "${_KLIP_TMP_SUM}" ]] && rm -f "${_KLIP_TMP_SUM}" || true
}
trap cleanup EXIT

# Colors (safe when piped or TERM is unset)
if [[ -t 1 ]] && command -v tput >/dev/null 2>&1; then
    BOLD="$(tput bold 2>/dev/null || echo '')"
    GREEN="$(tput setaf 2 2>/dev/null || echo '')"
    YELLOW="$(tput setaf 3 2>/dev/null || echo '')"
    RED="$(tput setaf 1 2>/dev/null || echo '')"
    CYAN="$(tput setaf 6 2>/dev/null || echo '')"
    RESET="$(tput sgr0 2>/dev/null || echo '')"
else
    BOLD="" GREEN="" YELLOW="" RED="" CYAN="" RESET=""
fi

info()    { echo "${CYAN}${BOLD}[INFO]${RESET} $*"; }
success() { echo "${GREEN}${BOLD}[✓]${RESET} $*"; }
warn()    { echo "${YELLOW}${BOLD}[!]${RESET} $*"; }
error()   { echo "${RED}${BOLD}[✗]${RESET} $*" >&2; }

print_help() {
    cat << 'EOF'
Klip Unified Installer (Linux x86_64 & macOS Apple Silicon)

Usage:
  install.sh [OPTIONS]

Options:
  --version TAG   Install a specific release tag (e.g. v0.13.0-alpha)
  --no-service    Do not install or start the login background service
  --no-tray       Do not install or start the system tray / menu bar icon
  --uninstall     Stop and remove klip, its service, and tray autostart
                  (keeps your settings, keys, and downloaded files safe)
  -h, --help      Show this help message and exit

Piped usage:
  curl -fsSL https://raw.githubusercontent.com/Tribal-Chief-001/Klip/main/scripts/install.sh | bash
  curl -fsSL https://raw.githubusercontent.com/Tribal-Chief-001/Klip/main/scripts/install.sh | bash -s -- --uninstall
EOF
}

while [[ $# -gt 0 ]]; do
    case "$1" in
        --uninstall)
            ACTION="uninstall"
            shift
            ;;
        --no-service)
            DO_SERVICE=0
            shift
            ;;
        --no-tray)
            DO_TRAY=0
            shift
            ;;
        --version)
            if [[ $# -lt 2 || -z "${2:-}" ]]; then
                error "--version requires a release tag (e.g. --version ${DEFAULT_TAG})"
                exit 1
            fi
            PINNED_VERSION="$2"
            shift 2
            ;;
        --version=*)
            PINNED_VERSION="${1#--version=}"
            if [[ -z "${PINNED_VERSION}" ]]; then
                error "--version requires a non-empty release tag"
                exit 1
            fi
            shift
            ;;
        -h|--help)
            print_help
            exit 0
            ;;
        *)
            error "Unknown option: $1 (use --help for usage)"
            exit 1
            ;;
    esac
done

OS_NAME="$(uname -s)"
ARCH="$(uname -m)"

print_banner() {
    echo "${CYAN}${BOLD}"
    cat << 'EOF'
 _    _ _
| | _| (_)_ __
| |/ / | | '_ \
|   <| | | |_) |
|_|\_\_|_| .__/
         |_|
End-to-End Encrypted Clipboard Sync
EOF
    echo "${RESET}"
}

uninstall_klip() {
    print_banner
    info "Uninstalling Klip (${OS_NAME})..."

    # 1. Remove tray autostart (using installed binary if present)
    if [[ -x "${KLIP_BIN}" ]]; then
        "${KLIP_BIN}" tray uninstall </dev/null >/dev/null 2>&1 || true
    fi

    # 2. Stop any running tray process
    if command -v pkill >/dev/null 2>&1; then
        pkill -f "${KLIP_BIN} tray run" 2>/dev/null || true
    fi

    # 3. Stop and remove OS background service
    if [[ "${OS_NAME}" == "Linux" ]]; then
        local UNIT_DIR="${XDG_CONFIG_HOME:-${HOME}/.config}/systemd/user"
        local UNIT_FILE="${UNIT_DIR}/klip.service"
        if command -v systemctl >/dev/null 2>&1 && systemctl --user status >/dev/null 2>&1; then
            systemctl --user disable --now klip.service </dev/null >/dev/null 2>&1 || true
            systemctl --user daemon-reload </dev/null >/dev/null 2>&1 || true
        fi
        if [[ -f "${UNIT_FILE}" ]]; then
            rm -f "${UNIT_FILE}"
            success "Removed systemd unit: ${UNIT_FILE}"
        fi
        local TRAY_DESKTOP="${XDG_CONFIG_HOME:-${HOME}/.config}/autostart/klip-tray.desktop"
        if [[ -f "${TRAY_DESKTOP}" ]] && grep -q "Created by \`klip tray install\`" "${TRAY_DESKTOP}" 2>/dev/null; then
            rm -f "${TRAY_DESKTOP}"
            success "Removed tray autostart entry: ${TRAY_DESKTOP}"
        fi
    elif [[ "${OS_NAME}" == "Darwin" ]]; then
        local DAEMON_PLIST="${HOME}/Library/LaunchAgents/com.klip.daemon.plist"
        local TRAY_PLIST="${HOME}/Library/LaunchAgents/com.klip.tray.plist"
        if command -v launchctl >/dev/null 2>&1; then
            [[ -f "${TRAY_PLIST}" ]] && launchctl unload -w "${TRAY_PLIST}" </dev/null >/dev/null 2>&1 || true
            [[ -f "${DAEMON_PLIST}" ]] && launchctl unload -w "${DAEMON_PLIST}" </dev/null >/dev/null 2>&1 || true
        fi
        if [[ -f "${DAEMON_PLIST}" ]]; then
            rm -f "${DAEMON_PLIST}"
            success "Removed launch agent: ${DAEMON_PLIST}"
        fi
        if [[ -f "${TRAY_PLIST}" ]] && grep -q "Created by \`klip tray install\`" "${TRAY_PLIST}" 2>/dev/null; then
            rm -f "${TRAY_PLIST}"
            success "Removed tray launch agent: ${TRAY_PLIST}"
        fi
    fi

    # 4. Stop any manually started daemon
    if [[ -x "${KLIP_BIN}" ]]; then
        "${KLIP_BIN}" stop </dev/null >/dev/null 2>&1 || true
    fi

    # 5. Remove binary
    if [[ -e "${KLIP_BIN}" || -L "${KLIP_BIN}" ]]; then
        rm -f "${KLIP_BIN}"
        success "Removed binary: ${KLIP_BIN}"
    else
        info "No binary found at ${KLIP_BIN}"
    fi

    echo ""
    success "Klip has been removed."
    if [[ "${OS_NAME}" == "Darwin" ]]; then
        info "Kept your settings/keys at: ${HOME}/Library/Application Support/com.klip.klip"
    else
        info "Kept your settings/keys at: ${XDG_CONFIG_HOME:-${HOME}/.config}/klip"
    fi
    info "Kept your received files at: ${HOME}/Downloads/Klip"
    info "Delete those folders manually only if you want to wipe your identity and pairings."
    exit 0
}

if [[ "${ACTION}" == "uninstall" ]]; then
    uninstall_klip
fi

# ------------------------------------------------------------------------------
# Install / Upgrade flow
# ------------------------------------------------------------------------------
print_banner

case "${OS_NAME}" in
    Linux|Darwin) ;;
    *)
        error "Unsupported OS: ${OS_NAME}. On Windows, use scripts/install.ps1 or Klip-Setup-*.exe."
        exit 1
        ;;
esac

mkdir -p "${INSTALL_DIR}"

sha256_file() {
    local file="$1"
    if command -v sha256sum >/dev/null 2>&1; then
        sha256sum "${file}" | awk '{print $1}'
    elif command -v shasum >/dev/null 2>&1; then
        shasum -a 256 "${file}" | awk '{print $1}'
    else
        echo ""
    fi
}

verify_checksum() {
    local url="$1"
    local file="$2"

    if ! command -v sha256sum >/dev/null 2>&1 && ! command -v shasum >/dev/null 2>&1; then
        warn "Neither sha256sum nor shasum found; skipping SHA-256 verification."
        return 0
    fi

    _KLIP_TMP_SUM="$(mktemp)"
    if curl -fsSL "${url}.sha256" -o "${_KLIP_TMP_SUM}" 2>/dev/null; then
        local expected actual
        expected="$(awk '{print $1}' "${_KLIP_TMP_SUM}" | tr -d '\r' | tr '[:upper:]' '[:lower:]')"
        actual="$(sha256_file "${file}" | tr '[:upper:]' '[:lower:]')"
        rm -f "${_KLIP_TMP_SUM}"
        _KLIP_TMP_SUM=""
        if [[ -z "${expected}" ]]; then
            error "Checksum file from ${url}.sha256 was empty or malformed."
            exit 1
        fi
        if [[ "${expected}" != "${actual}" ]]; then
            error "SHA-256 verification FAILED for ${url}!"
            error "  expected: ${expected}"
            error "  actual:   ${actual}"
            exit 1
        fi
        success "Verified SHA-256 checksum"
    else
        rm -f "${_KLIP_TMP_SUM}"
        _KLIP_TMP_SUM=""
        warn "Checksum file unavailable for ${url}; continuing without hash verification."
    fi
}

install_from_cargo() {
    if command -v cargo >/dev/null 2>&1; then
        info "Installing klip from source via cargo (this may take a few minutes)..."
        cargo install --git "https://github.com/${REPO}" klip-cli --bin klip --root "${HOME}/.local" --force </dev/null
        if [[ "${OS_NAME}" == "Darwin" ]]; then
            xattr -d com.apple.quarantine "${KLIP_BIN}" 2>/dev/null || true
        fi
        success "Installed klip binary via cargo to ${KLIP_BIN}"
        return 0
    fi
    return 1
}

find_or_build_binary() {
    local SRC="${BASH_SOURCE[0]:-}"
    local SCRIPT_DIR=""
    local REPO_ROOT=""
    if [[ -n "${SRC}" && -f "${SRC}" ]]; then
        SCRIPT_DIR="$(cd "$(dirname "${SRC}")" && pwd)"
        REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
    fi

    _KLIP_TMP_BIN="$(mktemp "${INSTALL_DIR}/.klip.tmp.XXXXXX")"

    if [[ -z "${PINNED_VERSION}" && -n "${REPO_ROOT}" && -f "${REPO_ROOT}/target/release/klip" ]]; then
        info "Found local release binary at target/release/klip"
        cp -f "${REPO_ROOT}/target/release/klip" "${_KLIP_TMP_BIN}"
    elif [[ -z "${PINNED_VERSION}" && -n "${REPO_ROOT}" && -f "${REPO_ROOT}/target/debug/klip" ]]; then
        info "Found local debug binary at target/debug/klip"
        cp -f "${REPO_ROOT}/target/debug/klip" "${_KLIP_TMP_BIN}"
    elif [[ -z "${PINNED_VERSION}" && -n "${REPO_ROOT}" && -f "${REPO_ROOT}/Cargo.toml" ]] && command -v cargo >/dev/null 2>&1; then
        info "Building klip from source in ${REPO_ROOT}..."
        (cd "${REPO_ROOT}" && cargo build --release --bin klip </dev/null)
        cp -f "${REPO_ROOT}/target/release/klip" "${_KLIP_TMP_BIN}"
    else
        local ASSET=""
        if [[ "${OS_NAME}" == "Linux" ]]; then
            case "${ARCH}" in
                x86_64|amd64) ASSET="klip-linux-x86_64" ;;
                *)
                    warn "No prebuilt Linux binary for architecture '${ARCH}'."
                    if install_from_cargo; then return 0; fi
                    error "Install Rust (https://rustup.rs) and run this script again to build from source."
                    exit 1
                    ;;
            esac
        elif [[ "${OS_NAME}" == "Darwin" ]]; then
            case "${ARCH}" in
                arm64|aarch64) ASSET="klip-macos-arm64" ;;
                x86_64)
                    warn "Prebuilt macOS binaries are currently for Apple Silicon (arm64) only."
                    if install_from_cargo; then return 0; fi
                    error "On Intel Macs, install Rust (https://rustup.rs) and re-run this script to build from source."
                    exit 1
                    ;;
                *)
                    warn "No prebuilt macOS binary for architecture '${ARCH}'."
                    if install_from_cargo; then return 0; fi
                    error "Install Rust (https://rustup.rs) and run this script again to build from source."
                    exit 1
                    ;;
            esac
        fi

        if ! command -v curl >/dev/null 2>&1; then
            error "curl is required to download Klip. Please install curl and retry."
            exit 1
        fi

        local DOWNLOAD_URL=""
        if [[ -n "${PINNED_VERSION}" ]]; then
            DOWNLOAD_URL="https://github.com/${REPO}/releases/download/${PINNED_VERSION}/${ASSET}"
            info "Downloading ${ASSET} (${PINNED_VERSION})..."
        else
            info "Finding latest ${ASSET} release on GitHub..."
            DOWNLOAD_URL="https://github.com/${REPO}/releases/download/${DEFAULT_TAG}/${ASSET}"
            local API_RESP DISCOVERED_URL
            API_RESP="$(curl -fsSL -H "User-Agent: Klip-Installer" "https://api.github.com/repos/${REPO}/releases?per_page=10" 2>/dev/null || true)"
            if [[ -n "${API_RESP}" ]]; then
                DISCOVERED_URL="$(echo "${API_RESP}" | grep -Eo "https://github\.com/${REPO}/releases/download/[^\"'[:space:]]*/${ASSET}\"" | tr -d '"' | head -n 1 || true)"
                if [[ -n "${DISCOVERED_URL}" ]]; then
                    DOWNLOAD_URL="${DISCOVERED_URL}"
                fi
            fi
            info "Downloading ${DOWNLOAD_URL}..."
        fi

        if curl -fsSL "${DOWNLOAD_URL}" -o "${_KLIP_TMP_BIN}"; then
            verify_checksum "${DOWNLOAD_URL}" "${_KLIP_TMP_BIN}"
            success "Downloaded prebuilt ${ASSET}"
        else
            if [[ -n "${PINNED_VERSION}" ]]; then
                error "Failed to download ${DOWNLOAD_URL}. Check the tag on https://github.com/${REPO}/releases"
                exit 1
            fi
            warn "Could not download ${DOWNLOAD_URL}. Falling back to cargo install..."
            if install_from_cargo; then return 0; fi
            error "Download failed and cargo is not installed. See https://github.com/${REPO}/releases"
            exit 1
        fi
    fi

    chmod 755 "${_KLIP_TMP_BIN}"
    mv -f "${_KLIP_TMP_BIN}" "${KLIP_BIN}"
    _KLIP_TMP_BIN=""

    if [[ "${OS_NAME}" == "Darwin" ]]; then
        xattr -d com.apple.quarantine "${KLIP_BIN}" 2>/dev/null || true
    fi
    success "Installed klip binary to ${KLIP_BIN}"
}

find_or_build_binary

# Update PATH idempotently
verify_path() {
    if [[ ":${PATH}:" == *":${INSTALL_DIR}:"* ]]; then
        success "PATH already includes ${INSTALL_DIR}"
        return 0
    fi

    warn "${INSTALL_DIR} is not currently in your PATH."
    local SHELL_RC=""
    if [[ "${OS_NAME}" == "Darwin" || "${SHELL:-}" == *"zsh"* ]]; then
        SHELL_RC="${HOME}/.zshrc"
    elif [[ "${SHELL:-}" == *"bash"* ]]; then
        SHELL_RC="${HOME}/.bashrc"
    else
        SHELL_RC="${HOME}/.profile"
    fi

    local PATH_LINE='export PATH="$HOME/.local/bin:$PATH"'
    if ! grep -Fqx "${PATH_LINE}" "${SHELL_RC}" 2>/dev/null; then
        printf '\n%s\n' "${PATH_LINE}" >> "${SHELL_RC}"
        info "Added ${PATH_LINE} to ${SHELL_RC}"
    fi
    export PATH="${INSTALL_DIR}:${PATH}"
}

verify_path

# Configure and (re)start background daemon service
configure_service() {
    if [[ "${DO_SERVICE}" -eq 0 ]]; then
        info "Skipping background service setup (--no-service)."
        return 0
    fi

    if [[ "${OS_NAME}" == "Linux" ]]; then
        if command -v systemctl >/dev/null 2>&1 && systemctl --user status >/dev/null 2>&1; then
            info "Configuring systemd user service..."
            "${KLIP_BIN}" install-service </dev/null
            systemctl --user daemon-reload </dev/null
            systemctl --user enable klip.service </dev/null >/dev/null
            # restart (not enable --now) ensures upgrades immediately load the new binary
            systemctl --user restart klip.service </dev/null
            success "systemd user service 'klip.service' enabled and (re)started"
        else
            warn "systemd user session not detected; starting klip daemon directly..."
            "${KLIP_BIN}" stop </dev/null >/dev/null 2>&1 || true
            "${KLIP_BIN}" start </dev/null || warn "Could not start daemon automatically. Run: klip start"
        fi
    elif [[ "${OS_NAME}" == "Darwin" ]]; then
        local PLIST="${HOME}/Library/LaunchAgents/com.klip.daemon.plist"
        info "Configuring macOS LaunchAgent..."
        "${KLIP_BIN}" stop </dev/null >/dev/null 2>&1 || true
        "${KLIP_BIN}" install-service </dev/null
        if command -v launchctl >/dev/null 2>&1; then
            launchctl unload "${PLIST}" </dev/null >/dev/null 2>&1 || true
            if launchctl load -w "${PLIST}" </dev/null >/dev/null 2>&1; then
                success "macOS LaunchAgent 'com.klip.daemon' loaded and started"
                return 0
            fi
        fi
        warn "Could not load LaunchAgent automatically; starting klip daemon directly..."
        "${KLIP_BIN}" start </dev/null || warn "Run: klip start"
    fi
}

configure_service

# Configure tray autostart and start immediately when a desktop session is active
configure_tray() {
    if [[ "${DO_TRAY}" -eq 0 ]]; then
        info "Skipping tray icon setup (--no-tray)."
        return 0
    fi

    local HAS_DESKTOP=0
    if [[ "${OS_NAME}" == "Darwin" ]]; then
        HAS_DESKTOP=1
    elif [[ -n "${DISPLAY:-}" || -n "${WAYLAND_DISPLAY:-}" ]]; then
        HAS_DESKTOP=1
    fi

    if [[ "${HAS_DESKTOP}" -eq 0 ]]; then
        info "No desktop session detected; skipping tray icon setup."
        return 0
    fi

    info "Configuring tray icon autostart..."
    if "${KLIP_BIN}" tray install </dev/null; then
        success "Tray icon configured to start at login"
    else
        warn "Could not configure tray autostart automatically (non-fatal)."
    fi

    info "Starting tray icon now..."
    local TRAY_OUT=""
    if TRAY_OUT="$("${KLIP_BIN}" tray start </dev/null 2>&1)"; then
        success "Tray icon started"
    elif echo "${TRAY_OUT}" | grep -qi "already running"; then
        info "Tray icon is already running."
    else
        warn "Tray icon could not start right now: ${TRAY_OUT}"
    fi
}

configure_tray

# Verify daemon health
echo ""
if [[ "${DO_SERVICE}" -eq 1 ]]; then
    info "Verifying Klip daemon health..."
    sleep 1
    if "${KLIP_BIN}" status </dev/null; then
        echo ""
        success "Klip is installed and running!"
    else
        warn "Klip installed, but daemon is still starting. Check with: klip status"
    fi
else
    success "Klip binary installed to ${KLIP_BIN}!"
fi

echo ""
echo "${BOLD}Next steps:${RESET}"
echo "  1. Link your phone / other PC:  ${CYAN}klip pair${RESET}"
echo "  2. Open the terminal app:       ${CYAN}klip${RESET}"
echo "  3. Check sync health anytime:   ${CYAN}klip status${RESET}"
if [[ "${OS_NAME}" == "Darwin" ]]; then
    echo "  4. If macOS asks about incoming network connections, click ${BOLD}Allow${RESET}."
    echo "  5. Logs: ~/Library/Logs/Klip/klip.log"
else
    echo "  4. Logs: journalctl --user -u klip.service -f"
fi
echo "  • Uninstall anytime: curl -fsSL https://raw.githubusercontent.com/${REPO}/main/scripts/install.sh | bash -s -- --uninstall"
echo "  • Open a new terminal tab if 'klip' is not found yet."
