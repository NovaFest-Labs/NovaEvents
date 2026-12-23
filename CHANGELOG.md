# Changelog

All notable changes to NovaEvents are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project's contract versions its contract and SDK, and records what each release changed here. Release versioning follows the contract's `Cargo.toml` version, asserted against the pushed `v*` git tag by the release workflow.

## [Unreleased]

### Added

- YAML issue forms for bug reports and feature requests, plus issue-template
  contact-link configuration.
- SDK checklist items in the pull request template for the type check, build,
  and test steps CI runs on the TypeScript SDK.
- `max_per_buyer` field on `TierInput` and `TicketTier`, per-event pause
  methods (`pause_event`, `unpause_event`, `is_event_paused`), and paginated
  organizer getters (`get_events_by_org_paged`, `get_org_events_by_status_paged`)
  in the TypeScript SDK client and its README reference tables and Types block.
- This changelog.

## [1.1.0] - 2026-12-22

### Added

- Contract-wide emergency pause and unpause controls for the admin, and
  per-event pause / unpause by the organizer, independent of the
  contract-wide pause.
- Paginated organizer event listings (`get_events_by_org_paged`,
  `get_org_events_by_status_paged`), with page size capped at 100.
- Event lifecycle controls: ending an event (`end_event`), cancelling one from
  Active or Ended status, and per-holder refund claims
  (`claim_ticket_refund`, `batch_claim_ticket_refunds`,
  `claim_sponsorship_refund`).
- Sponsor-claimed revenue sharing (`claim_sponsor_revenue`) after an event
  ends, recorded in the payout ledger.
- Organizer-triggered payouts after an event ends, singly (`payout`) or
  batched to a whole crew in one all-or-nothing call (`batch_payout`).
- Ticket resale rules per event (price cap and organizer royalty in basis
  points) and the paid resale path (`set_resale_rules`, `resell_ticket`,
  `get_resale_rules`, royalty records).
- Ticket transfers (`transfer_ticket`), rejected when the target is already
  the owner.
- Editing an event's details (`update_event_details`) until its first ticket
  sells.
- Batched ticket purchase (`buy_tickets`) and an optional per-tier purchase
  cap per buyer (`max_per_buyer`).
- Two-step admin transfer (`propose_admin`, `accept_admin`) alongside direct
  `set_admin` rotation.
- Storage TTL extension for events (`bump_event_ttl`) and TTL extension on
  event status/detail write paths.
- Aggregated financial summary per event (`get_event_summary`), including the
  audited invariant
  `total_collected == total_paid_out + refunded_total + balance`.
- Introspection queries for the contract version and public input limits
  (`get_contract_version`, `get_limits`).
- A TypeScript SDK for the contract, under `sdk/`.
- An end-to-end lifecycle verification script (`scripts/e2e_lifecycle.sh`)
  against a local sandbox or public testnet, including a deployment script
  (`scripts/deploy-testnet.sh`).
- On-chain events emitted for state-changing actions and contract metadata
  exposed via `contractmeta!`.

### Changed

- Input limits enforced at the boundary: tier counts, per-event sponsorship
  and payout caps, and event name/description/venue length caps.
- Effects-before-interactions ordering in `buy_ticket` and `sponsor_event`,
  and admin authorization required on `initialize`.

### Fixed

- Typed `#[contracterror]` error handling replaced panic-based failures
  throughout the contract.

## [0.1.0] - 2026-06-03

### Added

- Initial implementation of the NovaEvents core contract: event creation with
  funding goal and ticket tiers, ticket purchase and redemption, sponsorships
  with per-sponsor share queries, organizer event listings, and read access
  to event state.

[Unreleased]: https://github.com/NovaFest-Labs/NovaEvents/compare/v1.1.0...HEAD
[1.1.0]: https://github.com/NovaFest-Labs/NovaEvents/commits/ac95c98
[0.1.0]: https://github.com/NovaFest-Labs/NovaEvents/commits/56c0892
