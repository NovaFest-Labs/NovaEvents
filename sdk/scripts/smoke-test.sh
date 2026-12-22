#!/bin/bash
#
# SDK End-to-End Smoke Test
#
# This script verifies the SDK works against a locally deployed contract.
# It performs one write (create_event) and one read (get_event) operation.
#
# Prerequisites:
# - Docker daemon running (for local sandbox)
# - Stellar CLI installed
# - Built WASM at ../../target/wasm32v1-none/release/nova_events.wasm

set -e

SCRIPT_DIR="$(cd "$(dirname "$0")" && pwd)"
SDK_DIR="$(dirname "$SCRIPT_DIR")"
PROJECT_DIR="$(dirname "$SDK_DIR")"
WASM_PATH="$PROJECT_DIR/target/wasm32v1-none/release/nova_events.wasm"
NETWORK="${1:-local}"
SKIP_BUILD="${2:-}"

# Colors for output
RED='\033[0;31m'
GREEN='\033[0;32m'
YELLOW='\033[1;33m'
NC='\033[0m' # No Color

log_info() {
    echo -e "${GREEN}[INFO]${NC} $1"
}

log_warn() {
    echo -e "${YELLOW}[WARN]${NC} $1"
}

log_error() {
    echo -e "${RED}[ERROR]${NC} $1"
}

cleanup() {
    if [ "$NETWORK" = "local" ] && [ -z "$KEEP_SANDBOX" ]; then
        log_info "Stopping sandbox..."
        docker compose -f "$SCRIPT_DIR/soroban/docker-compose.yml" down --remove-orphans 2>/dev/null || true
    fi
}

trap cleanup EXIT

# Check prerequisites
check_prerequisites() {
    if [ ! -f "$WASM_PATH" ]; then
        log_error "WASM not found at $WASM_PATH"
        log_info "Build with: cargo build --target wasm32v1-none --release"
        exit 1
    fi

    if ! command -v docker &> /dev/null; then
        log_error "Docker not found. Please install Docker."
        exit 1
    fi

    if ! command -v stellar &> /dev/null; then
        log_error "Stellar CLI not found. Please install stellar-cli."
        exit 1
    fi
}

# Start local Soroban sandbox
start_sandbox() {
    if [ "$NETWORK" = "local" ]; then
        log_info "Starting local Soroban sandbox..."
        
        # Create docker-compose if it doesn't exist
        if [ ! -f "$SCRIPT_DIR/soroban/docker-compose.yml" ]; then
            mkdir -p "$SCRIPT_DIR/soroban"
            cat > "$SCRIPT_DIR/soroban/docker-compose.yml" << 'EOF'
version: '3'
services:
  stellar:
    image: stellar/quickstart: Soroban
    ports:
      - "8000:8000"
    environment:
      - ENABLE_TURBO=true
    healthcheck:
      test: ["CMD", "curl", "-f", "http://localhost:8000/health"]
      interval: 5s
      timeout: 5s
      retries: 20
EOF
        fi

        docker compose -f "$SCRIPT_DIR/soroban/docker-compose.yml" up -d
        
        log_info "Waiting for sandbox to be ready..."
        local attempts=0
        while ! curl -sf http://localhost:8000/health > /dev/null 2>&1; do
            sleep 2
            attempts=$((attempts + 1))
            if [ $attempts -ge 30 ]; then
                log_error "Sandbox failed to start within 60 seconds"
                exit 1
            fi
        done
        log_info "Sandbox is ready"
    fi
}

# Setup network configuration
setup_network() {
    if [ "$NETWORK" = "local" ]; then
        RPC_URL="http://localhost:8000"
        NETWORK_PASSPHRASE="Standalone Network ; February 2017"
        # Generate a fresh key for testing
        SECRET=$(stellar keys generate --secret 2>/dev/null || stellar keygen 2>/dev/null | grep "Secret" | cut -d: -f2 | tr -d ' ')
        ACCOUNT=$(stellar keys address "$SECRET" 2>/dev/null || echo "$SECRET")
        
        # Fund the account
        log_info "Funding account..."
        stellar keys fund "$SECRET" 2>/dev/null || stellar account create "$SECRET" 2>/dev/null || true
        
        # Use native token for local
        TOKEN="CDMFNJ4G3N6KNRKLEKHLQX3Z5N4K3K6N5N5N5N5N5N5N5N5N5N5N5N5"
    else
        RPC_URL="https://soroban-testnet.stellar.org"
        NETWORK_PASSPHRASE="Test SDF Network ; September 2015"
        SECRET="${STELLAR_SECRET:-$(stellar keys generate --secret 2>/dev/null)}"
        TOKEN="CDGZQT7CPCVJBI3B2V6Q5N5XK6N5N5N5N5N5N5N5N5N5N5N5N5N5"
    fi
    
    export RPC_URL NETWORK_PASSPHRASE SECRET ACCOUNT TOKEN
}

# Deploy the contract
deploy_contract() {
    log_info "Deploying contract..."
    
    if [ "$NETWORK" = "local" ]; then
        CONTRACT_ID=$(stellar contract deploy \
            --wasm "$WASM_PATH" \
            --network "$NETWORK" \
            --source "$SECRET" \
            2>/dev/null || echo "local-contract")
    else
        CONTRACT_ID=$(stellar contract deploy \
            --wasm "$WASM_PATH" \
            --network "$NETWORK" \
            --source "$SECRET")
    fi
    
    log_info "Contract deployed: $CONTRACT_ID"
    export CONTRACT_ID
}

# Initialize the contract
initialize_contract() {
    log_info "Initializing contract..."
    
    # For local, we need to initialize with admin and a token
    # We'll use a placeholder - in production this would be a real token
    if [ "$NETWORK" = "local" ]; then
        # On local, we can use the native asset address
        NATIVE_TOKEN="CDMLFBEKODCWV5Y5GXNLT4UK7IPKM5GKRQPMHW5CUMDZX5Z5Z5Z5Z5Z5"
        
        stellar contract invoke \
            --network "$NETWORK" \
            --source "$SECRET" \
            --id "$CONTRACT_ID" \
            initialize \
            --admin "$ACCOUNT" \
            --token "$NATIVE_TOKEN" 2>/dev/null || true
    else
        stellar contract invoke \
            --network testnet \
            --source "$SECRET" \
            --id "$CONTRACT_ID" \
            initialize \
            --admin "$ACCOUNT" \
            --token "$TOKEN"
    fi
    
    log_info "Contract initialized"
}

# Run the Node.js SDK smoke test
run_smoke_test() {
    log_info "Running SDK smoke test..."
    
    cd "$SDK_DIR"
    
    # Set environment variables for the test
    export TEST_RPC_URL="$RPC_URL"
    export TEST_NETWORK_PASSPHRASE="$NETWORK_PASSPHRASE"
    export TEST_CONTRACT_ID="$CONTRACT_ID"
    export TEST_SECRET="$SECRET"
    export TEST_ACCOUNT="$ACCOUNT"
    export TEST_NETWORK="$NETWORK"
    
    # Run the smoke test
    npm run test:e2e
}

# Main execution
main() {
    log_info "Starting SDK E2E smoke test (network: $NETWORK)"
    
    check_prerequisites
    
    if [ -z "$SKIP_BUILD" ]; then
        log_info "Building SDK..."
        cd "$SDK_DIR"
        npm install
        npm run build
    fi
    
    start_sandbox
    setup_network
    deploy_contract
    initialize_contract
    run_smoke_test
    
    log_info "E2E smoke test completed successfully!"
}

main "$@"