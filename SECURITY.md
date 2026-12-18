# Security Policy

## Supported Versions

NovaEvents is currently in active development and deployed to Stellar testnet. The contract address published in the README is an early deployment that does not expose the full current interface — contributors and users should deploy their own instance for testing.

| Version / Deployment | Supported |
|----------------------|-----------|
| Latest `main` branch | ✅ Yes |
| Testnet contract `CABTSQO…` | ⚠️ Partial — missing several entrypoints added since initial deploy |
| Mainnet | 🚫 Not yet deployed |

Once the contract is deployed to Stellar mainnet, only the most recent released version will receive security fixes.

## Reporting a Vulnerability

NovaEvents is a smart contract that handles real USDC value on-chain. If you discover a vulnerability — especially anything that could allow unauthorized fund withdrawal, bypass of access controls, or manipulation of event state — please report it privately rather than opening a public GitHub issue.

### How to report

**Preferred:** Use GitHub's private vulnerability reporting:

👉 [https://github.com/NovaFest-Labs/NovaEvents/security/advisories/new](https://github.com/NovaFest-Labs/NovaEvents/security/advisories/new)

This keeps the details confidential until a fix is in place and lets us coordinate a disclosure timeline with you.

### What to include

A useful report covers:

- A description of the vulnerability and which part of the contract it affects
- Steps to reproduce or a proof-of-concept (a failing test or a crafted transaction sequence is ideal)
- Your assessment of the impact (what an attacker could do, under what conditions)
- Whether you believe it is exploitable on the current testnet deployment

### What to expect

- **Acknowledgement** within 48 hours of receiving your report
- **Status update** within 7 days with our assessment and a rough timeline for a fix
- **Credit** in the fix PR and release notes if you'd like it (opt-in)

We ask that you give us a reasonable window to address the issue before any public disclosure. For critical findings affecting live funds, we will work with you on a coordinated disclosure timeline.

## Scope

The primary scope for this policy is the Soroban smart contract in `src/`. The TypeScript SDK in `sdk/` and the shell scripts in `scripts/` are out of scope for bounties but we still welcome reports.

Findings in third-party dependencies (Soroban SDK, Stellar CLI) should be reported upstream to those projects.

## Checks-Effects-Interactions Audit

Soroban's execution model does not give an external `TokenClient` call the kind of arbitrary reentrant callback into *this* contract that Solidity's `call`/fallback mechanism does — there is no way for the token contract invoked below to call back into `NovaEventsContract` mid-call and observe or mutate state before our own write lands. That said, the contract still follows checks-effects-interactions as a matter of discipline (defense in depth, and so a future token implementation or SDK change can't silently break the invariant). The four functions that move USDC via `TokenClient` all write their persistent-storage state *before* the token transfer:

- **`buy_tickets`** (`src/lib.rs`): writes the updated `Tiers` (new `tickets_sold`), the buyer's `TierBuyerCount`, the event's `balance`, the `TicketCounter`, and every new `Ticket` record — all via `env.storage().persistent().set(...)` — before the single `TokenClient::transfer` call that pulls USDC from the buyer.
- **`payout`** (`src/lib.rs`): deducts `amount` from `event.balance` and appends to `Payouts`, persisting both, before the `TokenClient::transfer` that disburses funds to `recipient`.
- **`resell_ticket`** (`src/lib.rs`): reassigns ticket ownership via `transfer_ticket_ownership` and records the royalty in `Royalties` before either `TokenClient::transfer` call (seller proceeds, then organizer royalty).
- **The refund-claim functions** (`claim_ticket_refund_inner`, `claim_sponsorship_refund`, `src/lib.rs`): set the `TicketRefunded`/`SponsorRefunded` flag, bump `RefundedTotal`, and deduct `event.balance` before the `TokenClient::transfer` that pays out the refund.

Existing tests already assert this ordering is correct in practice, by calling a read-only getter in a separate contract invocation right after the state-changing call returns (not relying on transaction atomicity to hide a bad intermediate state): `test_buy_ticket` checks `get_tiers(...).tickets_sold` after `buy_ticket`; the sponsorship/payout tests check `get_balance(...)` after `sponsor_event`/`payout`; the resale tests check `get_ticket(...).owner` after `resell_ticket`; and the refund tests check `is_ticket_refunded`/`is_sponsor_refunded` after a claim. No gap was found, so no new regression test was added for this audit — the deliverable here is this documented review.
