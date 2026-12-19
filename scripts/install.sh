#!/usr/bin/env bash
# ==============================================================================
# Klip Linux Production Installer & Service Configurator
# Zero-friction setup: installs binary, systemd user service, tray autostart & PATH
# ==============================================================================
set -euo pipefail

BOLD="$(tput bold 2>/dev/null || echo '')"
GREEN="$(tput setaf 2 2>/dev/null || echo '')"
YELLOW="$(tput setaf 3 2>/dev/null || echo '')"
RED="$(tput setaf 1 2>/dev/null || echo '')"
CYAN="$(tput setaf 6 2>/dev/null || echo '')"
RESET="$(tput sgr0 2>/dev/null || echo '')"

info()    { echo "${CYAN}${BOLD}[INFO]${RESET} $*"; }
success() { echo "${GREEN}${BOLD}[✓]${RESET} $*"; }
warn()    { echo "${YELLOW}${BOLD}[!]${RESET} $*"; }
error()   { echo "${RED}${BOLD}[✗]${RESET} $*" >&2; }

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

# 1. Determine target directory
INSTALL_DIR="${HOME}/.local/bin"
mkdir -p "${INSTALL_DIR}"

KLIP_BIN="${INSTALL_DIR}/klip"

# 2. Locate or compile klip binary
find_or_build_binary() {
    local SRC="${BASH_SOURCE[0]:-}"
    local SCRIPT_DIR=""
    local REPO_ROOT=""
    if [[ -n "${SRC}" && -f "${SRC}" ]]; then
        SCRIPT_DIR="$(cd "$(dirname "${SRC}")" && pwd)"
        REPO_ROOT="$(cd "${SCRIPT_DIR}/.." && pwd)"
    fi

    local TMP_BIN
    TMP_BIN="$(mktemp "${INSTALL_DIR}/.klip.tmp.XXXXXX")"
    trap 'rm -f "${TMP_BIN:-}"' RETURN

    if [[ -n "${REPO_ROOT}" && -f "${REPO_ROOT}/target/release/klip" ]]; then
        info "Found compiled binary at target/release/klip"
        cp -f "${REPO_ROOT}/target/release/klip" "${TMP_BIN}"
    elif [[ -n "${REPO_ROOT}" && -f "${REPO_ROOT}/target/debug/klip" ]]; then
        info "Found debug binary at target/debug/klip"
        cp -f "${REPO_ROOT}/target/debug/klip" "${TMP_BIN}"
    elif [[ -n "${REPO_ROOT}" && -f "${REPO_ROOT}/Cargo.toml" ]] && command -v cargo >/dev/null 2>&1; then
        info "Building klip from source in ${REPO_ROOT}..."
        (cd "${REPO_ROOT}" && cargo build --release --bin klip)
        cp -f "${REPO_ROOT}/target/release/klip" "${TMP_BIN}"
    else
        info "Attempting to download latest prebuilt release from GitHub..."
        ARCH="$(uname -m)"
        case "${ARCH}" in
            x86_64)  TARGET="linux-x86_64" ;;
            *)       error "Unsupported architecture: ${ARCH}. Prebuilt releases are currently available for x86_64."; exit 1 ;;
        esac

        ASSET="klip-${TARGET}"
        DOWNLOAD_URL="https://github.com/Tribal-Chief-001/Klip/releases/download/v0.13.0-alpha/${ASSET}"
        RELEASES_API="https://api.github.com/repos/Tribal-Chief-001/Klip/releases"

        if command -v curl >/dev/null 2>&1; then
            API_RESP="$(curl -sSL -H "User-Agent: Klip-Installer" "${RELEASES_API}" 2>/dev/null || true)"
            if [[ -n "${API_RESP}" ]]; then
                DISCOVERED_URL="$(echo "${API_RESP}" | grep -Eo "https://github\.com/Tribal-Chief-001/Klip/releases/download/[^\"']*/${ASSET}\"" | tr -d '"' | head -n 1 || true)"
                if [[ -n "${DISCOVERED_URL}" ]]; then
                    DOWNLOAD_URL="${DISCOVERED_URL}"
                fi
            fi
        fi

        if curl -fsSL "${DOWNLOAD_URL}" -o "${TMP_BIN}" 2>/dev/null; then
            if command -v sha256sum >/dev/null 2>&1; then
                local TMP_SUM
                TMP_SUM="$(mktemp)"
                if curl -fsSL "${DOWNLOAD_URL}.sha256" -o "${TMP_SUM}" 2>/dev/null; then
                    local EXPECTED ACTUAL
                    EXPECTED="$(awk '{print $1}' "${TMP_SUM}" | tr -d '\r')"
                    ACTUAL="$(sha256sum "${TMP_BIN}" | awk '{print $1}')"
                    rm -f "${TMP_SUM}"
                    if [[ -n "${EXPECTED}" && "${EXPECTED}" != "${ACTUAL}" ]]; then
                        error "SHA-256 verification failed for ${DOWNLOAD_URL}!"
                        exit 1
                    fi
                    success "Verified SHA-256 checksum"
                else
                    rm -f "${TMP_SUM}"
                    warn "Checksum file unavailable for ${DOWNLOAD_URL}; continuing without hash verification"
                fi
            fi
            success "Downloaded prebuilt klip binary"
        else
            LATEST_URL="https://github.com/Tribal-Chief-001/Klip/releases/latest/download/${ASSET}"
            if curl -fsSL "${LATEST_URL}" -o "${TMP_BIN}" 2>/dev/null; then
                success "Downloaded latest klip binary"
            else
                warn "Could not download prebuilt binary from ${DOWNLOAD_URL}. Falling back to cargo install..."
                if command -v cargo >/dev/null 2>&1; then
                    cargo install --git https://github.com/Tribal-Chief-001/Klip klip-cli --bin klip --root "${HOME}/.local" --force
                    success "Installed klip binary via cargo to ${KLIP_BIN}"
                    return
                else
                    error "Neither prebuilt binary nor cargo found. Please install Rust or download klip manually."
                    exit 1
                fi
            fi
        fi
    fi

    chmod +x "${TMP_BIN}"
    mv -f "${TMP_BIN}" "${KLIP_BIN}"
    success "Installed klip binary to ${KLIP_BIN}"
}

find_or_build_binary

# 3. Verify PATH
verify_path() {
    if [[ ":$PATH:" != *":${INSTALL_DIR}:"* ]]; then
        warn "${INSTALL_DIR} is not currently in your PATH!"
        SHELL_RC=""
        if [[ "${SHELL:-}" == *"zsh"* ]]; then
            SHELL_RC="${HOME}/.zshrc"
        elif [[ "${SHELL:-}" == *"bash"* ]]; then
            SHELL_RC="${HOME}/.bashrc"
        else
            SHELL_RC="${HOME}/.profile"
        fi

        PATH_LINE='export PATH="$HOME/.local/bin:$PATH"'
        if [[ -n "${SHELL_RC}" ]]; then
            if ! grep -Fqx "${PATH_LINE}" "${SHELL_RC}" 2>/dev/null; then
                echo "${PATH_LINE}" >> "${SHELL_RC}"
                info "Added ${PATH_LINE} to ${SHELL_RC}"
            fi
            export PATH="${INSTALL_DIR}:${PATH}"
        fi
    else
        success "PATH includes ${INSTALL_DIR}"
    fi
}

verify_path

# 4. Configure systemd user service
configure_systemd() {
    if command -v systemctl >/dev/null 2>&1 && systemctl --user status >/dev/null 2>&1; then
        info "Configuring systemd user service..."
        "${KLIP_BIN}" install-service
        systemctl --user daemon-reload
        systemctl --user enable --now klip.service
        success "systemd user service 'klip.service' enabled and started"
    else
        warn "systemd user session not detected. Starting klip daemon directly in background..."
        "${KLIP_BIN}" start || true
    fi
}

configure_systemd

# 5. Configure desktop tray autostart
configure_tray() {
    if [[ -n "${DISPLAY:-}" ]] || [[ -n "${WAYLAND_DISPLAY:-}" ]]; then
        info "Desktop session detected. Configuring tray autostart..."
        "${KLIP_BIN}" tray install || warn "Could not configure tray autostart automatically."
    fi
}

configure_tray

# 6. Verify installation
echo ""
info "Verifying Klip daemon health..."
sleep 1
if "${KLIP_BIN}" status; then
    echo ""
    success "Klip installation completed successfully!"
    echo "  - CLI Piping:     echo 'hello' | klip copy   &&   klip paste"
    echo "  - Interactive UI: klip"
    echo "  - Pairing:        klip pair"
    echo "  - Service Logs:   journalctl --user -u klip.service -f"
else
    warn "Klip installed, but daemon might still be initializing. Try: klip status"
fi
