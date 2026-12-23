# NovaEvents

[![CI](https://github.com/NovaFest-Labs/NovaEvents/actions/workflows/ci.yml/badge.svg)](https://github.com/NovaFest-Labs/NovaEvents/actions/workflows/ci.yml)

> A Soroban smart contract platform for transparent event management on Stellar — featuring sponsorship funding, multi-tier ticketing, and automated payouts, all settled and verifiable on-chain.

## Overview

NovaEvents brings end-to-end transparency to event management. Every financial action — sponsor contributions, ticket sales, and post-event payouts — happens on-chain, so all stakeholders can see exactly how money flows through an event.

The core idea: events lose trust when funding and spending happen behind closed doors. Here, sponsors can see what every other sponsor contributed, attendees know their tickets are genuinely owned and verifiable, and everyone can trace how the collected funds were ultimately spent. There are no hidden ledgers — the contract *is* the ledger.

The platform supports:

- **Event organizers** create and manage events with funding goals and multiple ticket tiers
- **Sponsors** contribute to event funding with full visibility into every other sponsor's contribution
- **Attendees** purchase tickets across price tiers, with on-chain proof of ownership
- **Workers** receive payouts directly through the platform once the event concludes
- **Everyone** benefits from transparent, trustless settlement — funds move on-chain and are auditable by anyone

NovaEvents is a Stellar-native rewrite of a prior version originally built and deployed on Lisk Sepolia (Solidity/Foundry). The concept, architecture, and role model are proven; this version reimplements them on Soroban to bring the platform to the Stellar ecosystem.

## Why this matters

Event funding today is opaque. Sponsors hand over money and rarely see how it's used or what others gave. Attendees buy tickets they can't independently verify. Workers chase payments after the event.

By moving the entire money flow on-chain, this platform turns an event into a transparent, auditable process:

- Sponsors contribute publicly and can see the full sponsorship picture in real time.
- Ticket sales settle on-chain, so revenue is visible, not self-reported.
- Payouts happen through the platform, so spending is traceable to the same ledger that collected the funds.

It also opens a door for the wider community: anyone whose work revolves around events — organizers, promoters, vendors, ticketing tools — has a transparent, programmable settlement layer to build on top of.

## Architecture

The platform is built around a Soroban smart contract (Rust) that holds event state and enforces the rules of funding, sales, and payouts. The contract is the single source of truth; clients (CLI, scripts, or a future frontend) read from and write to it through the Stellar network.

Admin transfers should use the two-step `propose_admin` → `accept_admin` path rather than a direct `set_admin` rotation, because the incoming admin must actively accept before the change takes effect.

### Core concepts

- **Event** — created by an organizer; holds metadata, a funding goal, ticket tiers, and the current balance of collected funds.
- **Ticket tier** — a named price level (e.g. General, VIP) with its own price and supply cap.
- **Ticket** — an on-chain ownership record tied to a buyer's address and a tier. Used for entry verification and (optionally) transfer.
- **Sponsorship** — a public contribution to an event's funding, recorded against the sponsor's address so all contributions are visible.
- **Payout** — a disbursement of collected funds to a recipient (e.g. a worker), recorded on-chain so spending is auditable.

### Roles

| Role | Can do |
|------|--------|
| Admin | Pause/unpause the contract, rotate admin directly with `set_admin`, or use the safer two-step `propose_admin` → `accept_admin` transfer (`set_admin` clears any pending proposal) |
| Organizer | Create events, define tiers, check in tickets, trigger payouts |
| Sponsor | Contribute funds to an event; view all sponsorships |
| Attendee | Buy tickets; hold and verify ownership; (optionally) transfer |
| Worker | Receive payouts |
| Anyone | Read event state, sponsorships, sales, and payouts |

## Project scope

This repository is built and contributed to in stages. The **core** is implemented first and deployed to Stellar testnet; the remaining features are tracked as open issues for contributors.

### Implemented

- Event creation with funding goal and one or more ticket tiers, and editing an event's details until its first ticket sells
- Ticket purchase in USDC, settled on-chain, producing an ownership record
- Check-in / redeem (organizer marks a ticket as used)
- Sponsorship contributions in USDC, recorded publicly per sponsor, with a per-sponsor share (in basis points) readable on-chain
- Event lifecycle controls: ending an event, and cancelling one from either Active or Ended status, after which each ticket holder and sponsor claims their own refund
- Organizer-triggered payouts to recipients (e.g. workers) after an event ends, recorded on-chain alongside the funds collected, either one at a time or batched to a whole crew in one all-or-nothing call (`batch_payout`)
- Sponsor-claimed revenue sharing from ticket revenue after an event ends, with one-time claims recorded in the payout ledger
- Ticket transfer, plus per-event resale rules (price cap and organizer royalty)
- An aggregated financial summary per event, so an auditor can verify collected vs. paid-out funds in one call
- Emergency pause / unpause controls for the contract admin
- Per-event pause / unpause by the event's organizer (`pause_event`, `unpause_event`, `is_event_paused`), independent of the contract-wide pause
- Paginated organizer event listings (`get_events_by_org_paged`, `get_org_events_by_status_paged`), with page size capped at 100
- Read access to event state, sponsorships, payouts, royalties, and ticket records
- Two-step admin transfer: `propose_admin` and `accept_admin`
- Introspection queries for the contract version and its public input limits (`get_contract_version`, `get_limits`, including the event name, description, and venue length caps)
- Batched ticket refunds for a cancelled event (`batch_claim_ticket_refunds`)
- Event storage TTL extension (`bump_event_ttl`)
- Optional per-tier purchase cap per buyer
- On-chain events emitted for state-changing actions
- Contract metadata exposed via `contractmeta!`
- A TypeScript SDK for the contract, in [`sdk/`](./sdk)

The rest of the platform lives in companion repositories: a web frontend with QR-code-based check-in ([NovaEvents-app](https://github.com/NovaFest-Labs/NovaEvents-app)) and an off-chain API for indexing, notifications, and media ([NovaEvents-api](https://github.com/NovaFest-Labs/NovaEvents-api)).

### Planned (open for contribution)
- Automated payroll distribution to workers (today payouts, single or batched, are still organizer-triggered)

If you're a contributor looking for where to start, check the **Issues** tab — each issue is scoped with clear acceptance criteria.

## Tech stack

- **Smart contracts:** Rust + [Soroban](https://soroban.stellar.org/)
- **Network:** Stellar (testnet for development)
- **Tooling:** Stellar CLI, `soroban-sdk`
- **Settlement token:** USDC on Stellar

## Getting started

### Prerequisites

- [Rust](https://www.rust-lang.org/tools/install) with the `wasm32v1-none` target
- [Stellar CLI](https://developers.stellar.org/docs/build/smart-contracts/getting-started/setup) v26+
- A funded Stellar testnet account (`stellar keys generate --network testnet <name>`)

### Install the WASM target

```bash
rustup target add wasm32v1-none
```

### Build

```bash
cargo build --target wasm32v1-none --release
```

The compiled WASM lands at `target/wasm32v1-none/release/nova_events.wasm`.

### Test

```bash
cargo test
```

### End-to-end lifecycle check

`cargo test` runs against an in-process `Env::default()`. To verify the contract
through the real Stellar CLI and RPC path — deploy, initialize, create an event,
sell tickets, transfer and check one in, take a sponsorship, disburse a payout,
and cancel a second event to exercise the pull-based ticket/sponsorship refund
path — run the lifecycle script:

```bash
# Local Soroban sandbox (requires a running Docker daemon)
./scripts/e2e_lifecycle.sh

# Or against the public testnet, no Docker needed
./scripts/e2e_lifecycle.sh --network testnet
```

The script deploys a fresh contract, funds four throwaway accounts (organizer,
attendee, sponsor, worker), and asserts both the happy path and the rejection
codes at each stage. It settles in the native Stellar Asset Contract rather than
USDC so it needs no issuer or trustline setup; the contract itself is
token-agnostic, so the flow is identical.

This is the recommended manual verification step before tagging a release.
See [CONTRIBUTING.md](./CONTRIBUTING.md#end-to-end-lifecycle-verification) for
the full option list.

### Deploy to testnet

You can automatically build, deploy, and initialize the contract on Stellar testnet using the deployment script:

```bash
# Deploys with your configured Stellar key identity
./scripts/deploy-testnet.sh --source <your-key-name>
```

Options:
- `--source <name>`: Keypair name to sign deployment (default: `default`)
- `--admin <address>`: Admin address to set during initialize (default: public address of `--source`)
- `--token <address>`: USDC token contract address (default: testnet USDC)
- `--skip-build`: Skip WASM build and deploy existing binary

**Testnet contract ID:** `CABTSQOXHOOAFFWBPDIXAPAL7KKV76WFL3WLGBUH6SLJ7R2BO5YNWKFU`

> ⚠️ This is an early deployment and is missing most entrypoints added since
> (`pause`/`unpause`, `end_event`, `cancel_event`, `payout`,
> `update_event_details`, `transfer_ticket`, resale rules, and more — run
> `stellar contract info interface --id <id> --network testnet` to see what
> it actually exposes). Deploy your own with `./scripts/deploy-testnet.sh`
> above to test anything beyond the original core flow.

**Testnet USDC token:** `CAUJTFVKA5WCN4ZPUDBRDAS3DT5HVKNQTLFT32KDAFVGJRTB7VPRVNRT`

## Contributing

Contributions are welcome. This project is open to developers, designers, and product builders who want to help bring transparent event infrastructure to Stellar.

Please read [CONTRIBUTING.md](./CONTRIBUTING.md) before opening a pull request, and browse the open issues for scoped tasks. Each issue describes what "done" looks like, so you know exactly what to build before you start. Notable changes to the contract and SDK are recorded in [CHANGELOG.md](./CHANGELOG.md).

## License

MIT
