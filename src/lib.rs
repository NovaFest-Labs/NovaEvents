#![no_std]

use soroban_sdk::{
    contract, contracterror, contractimpl, contractmeta, contracttype,
    token::Client as TokenClient, Address, Env, String, Symbol, Vec,
};

/// Derived from Cargo.toml so the on-chain version and crate version stay in sync.
const CONTRACT_VERSION: &str = env!("CARGO_PKG_VERSION");

contractmeta!(
    key = "Description",
    val = "NovaEvents: on-chain event ticketing, sponsorships, and payouts."
);
contractmeta!(key = "Version", val = "1.1.0");

/// Maximum number of ticket tiers allowed per event.
const MAX_TIERS: u32 = 20;

/// Maximum number of sponsorships allowed per event, bounding the cost of
/// get_sponsorships/get_sponsor_share, which both scan the full list.
const MAX_SPONSORSHIPS: u32 = 100;

/// Maximum number of payouts recorded per event, bounding the cost of
/// get_payouts, which scans the full list.
const MAX_PAYOUTS: u32 = 100;

/// Maximum number of royalty records per event, bounding the cost of
/// get_royalties, which scans the full list. Set conservatively to account for
/// Soroban's contract data entry size limit (65536 bytes).
const MAX_ROYALTIES: u32 = 800;

/// Maximum number of events a single organizer may create, bounding the cost of
/// get_events_by_organizer, which scans the full list.
const MAX_EVENTS_PER_ORGANIZER: u32 = 1_000;

/// Maximum page size accepted by the `_paginated` getters below, regardless
/// of what a caller requests.
const MAX_PAGE_LIMIT: u32 = 100;

/// Maximum event name length (bytes) accepted by create/update details.
const MAX_NAME_LEN: u32 = 100;
/// Maximum event description length (bytes) accepted by create/update details.
const MAX_DESCRIPTION_LEN: u32 = 2_000;
/// Maximum event venue length (bytes) accepted by create/update details.
const MAX_VENUE_LEN: u32 = 200;

/// Soroban persistent storage entries expire (become unreadable) once their
/// TTL — the number of ledgers left until expiry — reaches zero, unless it is
/// extended via `extend_ttl`. At ~5s/ledger this is roughly 30 days of
/// ledgers; `create_event` bumps every entity it writes to this on creation
/// so a fresh event survives a month with zero further activity, and
/// `bump_event_ttl` lets anyone (no auth required — this can only extend an
/// entry's life, never shorten or expose anything) renew it again, e.g. an
/// off-chain keeper job calling it periodically for events still worth
/// keeping readable.
const TTL_EXTEND_TO: u32 = 518_400;
/// Only re-extend once the remaining TTL drops below this, so a bump that's
/// already fresh doesn't cost a write for nothing.
const TTL_EXTEND_THRESHOLD: u32 = 100_000;

/// Extends `key`'s persistent-storage TTL to `TTL_EXTEND_TO` ledgers if it
/// has dropped below `TTL_EXTEND_THRESHOLD`. See `TTL_EXTEND_TO` above.
fn bump_ttl<K>(env: &Env, key: &K)
where
    K: soroban_sdk::IntoVal<Env, soroban_sdk::Val>,
{
    env.storage()
        .persistent()
        .extend_ttl(key, TTL_EXTEND_THRESHOLD, TTL_EXTEND_TO);
}

/// Returns the `[offset, offset + limit)` slice of `items`, clamping `limit`
/// to `MAX_PAGE_LIMIT` and returning an empty `Vec` for an out-of-range
/// `offset` instead of erroring.
fn paginate(env: &Env, items: &Vec<u32>, offset: u32, limit: u32) -> Vec<u32> {
    let limit = limit.min(MAX_PAGE_LIMIT);
    let len = items.len();
    let mut page = Vec::new(env);
    if offset >= len {
        return page;
    }
    let end = offset.saturating_add(limit).min(len);
    for i in offset..end {
        page.push_back(items.get(i).unwrap());
    }
    page
}

// ─── Error enum ───────────────────────────────────────────────────────────────

/// All structured failure codes returned by the contract.
/// Using `#[contracterror]` means callers receive a typed, distinguishable
/// error code instead of an opaque panic trap.
#[contracterror]
#[derive(Copy, Clone, Debug, PartialEq)]
#[repr(u32)]
pub enum Error {
    /// Contract has already been initialised.
    AlreadyInitialized = 1,
    /// Contract has not been initialised yet.
    NotInitialized = 2,
    /// The requested event does not exist.
    EventNotFound = 3,
    /// The requested ticket does not exist.
    TicketNotFound = 4,
    /// Tier storage for an event is missing (internal inconsistency).
    TiersNotFound = 5,
    /// Caller is not the organizer of the event.
    Unauthorized = 6,
    /// Event is not in Active status.
    EventNotActive = 7,
    /// Ticket has already been redeemed.
    AlreadyRedeemed = 8,
    /// The requested tier index is out of range.
    InvalidTier = 9,
    /// The requested tier has no remaining supply.
    TierSoldOut = 10,
    /// Event must have at least one tier.
    NoTiers = 11,
    /// Event exceeds the maximum allowed number of tiers.
    TooManyTiers = 12,
    /// Funding goal must be a positive amount.
    InvalidFundingGoal = 13,
    /// Event name must not be empty.
    EmptyName = 14,
    /// Event description must not be empty.
    EmptyDescription = 15,
    /// Event venue must not be empty.
    EmptyVenue = 16,
    /// Event date must not be in the past.
    DateInPast = 17,
    /// Tier price must be a positive amount.
    InvalidTierPrice = 18,
    /// Tier supply cap must be at least 1.
    InvalidTierSupply = 19,
    /// Sponsorship amount must be positive.
    InvalidAmount = 20,
    /// Event has reached the maximum number of sponsorships.
    TooManySponsors = 21,
    /// Caller is not the current ticket owner.
    NotOwner = 22,
    /// Payout amount exceeds the event's current balance.
    InsufficientBalance = 23,
    /// Event is not in Ended status.
    EventNotEnded = 24,
    /// Event has reached the maximum number of recorded payouts.
    TooManyPayouts = 25,
    /// Recipient must differ from the ticket's current owner.
    InvalidRecipient = 26,
    /// Contract is currently paused by admin.
    ContractPaused = 27,
    /// Event details can no longer be edited once any tier has sold a ticket.
    EventDetailsLocked = 28,
    /// Resale max price must be a positive amount.
    InvalidMaxResalePrice = 29,
    /// Royalty basis points must be between 0 and 10_000.
    InvalidRoyaltyBps = 30,
    /// Resale price is negative, or a nonzero price exceeds the event's
    /// configured max resale price. A price of exactly 0 is always a free
    /// transfer and never returns this error.
    ResalePriceExceedsCap = 31,
    /// Event has reached the maximum number of recorded royalties.
    TooManyRoyalties = 32,
    /// Organizer has reached the maximum number of events they may create.
    TooManyEvents = 33,
    /// Tier name must not be empty.
    EmptyTierName = 34,
    /// Refunds can only be claimed once the event is `Cancelled`.
    EventNotCancelled = 35,
    /// This ticket or sponsor has already claimed its refund (ticket-only path).
    AlreadyRefunded = 36,
    /// The caller has no sponsorship on this event to refund (ticket-only path).
    NoRefundDue = 37,
    /// The sponsor's revenue share has already been claimed via `claim_sponsor_revenue`.
    RevenueAlreadyClaimed = 45,
    /// The sponsor has no revenue share due (either total sponsorship is zero,
    /// the sponsor never contributed, or the share computation yields zero).
    NoRevenueDue = 46,
    /// The organizer has withdrawn the sponsor revenue residual for this event.
    SponsorResidualWithdrawn = 47,
    /// Event name exceeds the maximum allowed length.
    NameTooLong = 38,
    /// Event description exceeds the maximum allowed length.
    DescriptionTooLong = 39,
    /// Event venue exceeds the maximum allowed length.
    VenueTooLong = 40,
    /// No admin transfer proposal is pending.
    NoPendingAdminProposal = 41,
    /// The purchase would exceed the tier's per-buyer ticket limit.
    MaxPerBuyerExceeded = 42,
    /// This specific event is paused by its organizer, independent of the
    /// contract-wide pause.
    EventPaused = 43,
    /// `batch_payout` was given a different number of recipients and amounts.
    BatchLengthMismatch = 44,
}

// ─── Types ────────────────────────────────────────────────────────────────────

/// Input shape for a ticket tier when creating an event.
#[contracttype]
#[derive(Clone)]
pub struct TierInput {
    /// Display name of the tier (e.g. "VIP", "General Admission").
    pub name: String,
    /// Price in USDC stroops (1 USDC = 10_000_000).
    pub price: i128,
    /// Maximum number of tickets that can be sold for this tier.
    pub supply_cap: u32,
    /// Maximum number of tickets one buyer may own for this tier.
    pub max_per_buyer: Option<u32>,
}

/// Stored state for a ticket tier, extended with live sales count.
#[contracttype]
#[derive(Clone, PartialEq, Debug)]
pub struct TicketTier {
    pub name: String,
    pub price: i128,
    pub supply_cap: u32,
    pub tickets_sold: u32,
    pub max_per_buyer: Option<u32>,
}

/// Public limits used by the contract when accepting event configuration.
#[contracttype]
#[derive(Clone, PartialEq, Debug)]
pub struct ContractLimits {
    pub max_tiers: u32,
    pub max_sponsorships: u32,
    pub max_payouts: u32,
    pub max_royalties: u32,
    pub max_events_per_organizer: u32,
    pub max_name_len: u32,
    pub max_description_len: u32,
    pub max_venue_len: u32,
}

#[contracttype]
#[derive(Clone, PartialEq, Debug)]
pub enum EventStatus {
    /// Open for ticket sales and sponsorships.
    Active,
    /// Closed by the organizer via `end_event`; the prerequisite for `payout`.
    Ended,
    /// Cancelled by the organizer via `cancel_event`; all funds refunded.
    Cancelled,
}

#[contracttype]
#[derive(Clone)]
pub struct Event {
    /// The address that created the event and controls its lifecycle.
    pub organizer: Address,
    pub name: String,
    pub description: String,
    pub venue: String,
    /// Unix timestamp of the event date.
    pub date_unix: u64,
    /// Funding goal in USDC stroops.
    pub funding_goal: i128,
    /// Current USDC balance held by the contract for this event.
    pub balance: i128,
    /// Active, Ended, or Cancelled — see `EventStatus`.
    pub status: EventStatus,
}

/// On-chain proof of ticket ownership.
#[contracttype]
#[derive(Clone)]
pub struct Ticket {
    /// The event this ticket belongs to.
    pub event_id: u32,
    /// Index into the event's tier list this ticket was bought/assigned in.
    pub tier_index: u32,
    /// The current owner's address.
    pub owner: Address,
    /// Whether the ticket has already been checked in at the door.
    pub redeemed: bool,
}

/// A public sponsorship contribution record.
#[contracttype]
#[derive(Clone)]
pub struct Sponsorship {
    /// The address that made the contribution.
    pub sponsor: Address,
    /// Amount contributed, in USDC stroops.
    pub amount: i128,
}

/// A record of a single payout disbursed from an event's balance.
#[contracttype]
#[derive(Clone)]
pub struct Payout {
    /// The address the funds were sent to.
    pub recipient: Address,
    /// Amount disbursed, in USDC stroops.
    pub amount: i128,
}

/// A record of a single resale royalty paid to the organizer.
/// Recorded each time `resell_ticket` routes a nonzero royalty to the organizer.
#[contracttype]
#[derive(Clone)]
pub struct Royalty {
    /// The ticket that was resold.
    pub ticket_id: u32,
    /// The royalty amount paid to the organizer (in USDC stroops).
    pub amount: i128,
}

/// Per-event resale rules for paid ticket transfers.
/// When set, `resell_ticket` caps the resale price at `max_price` and routes
/// `royalty_bps` (basis points, 1 bp = 0.01%) of the price to the organizer.
#[contracttype]
#[derive(Clone, PartialEq, Debug)]
pub struct ResaleRules {
    /// The highest price a resale may be listed at, in USDC stroops.
    pub max_price: i128,
    /// Share of the resale price routed to the organizer, in basis points.
    pub royalty_bps: u32,
}

/// Aggregated financial view of an event, so an auditor can confirm in one call
/// that every unit collected is still held, paid out, or refunded.
///
/// The contract guarantees
/// `total_collected == total_paid_out + refunded_total + balance`.
/// Resale royalties are paid peer-to-peer (buyer → organizer) and never touch
/// the event balance, so `royalty_total` is tracked separately and is not
/// part of `total_collected` or this identity — it's included purely for a
/// complete audit picture.
#[contracttype]
#[derive(Clone, PartialEq, Debug)]
pub struct EventSummary {
    /// Sum of every ticket sold, priced at its tier.
    pub ticket_revenue: i128,
    /// Sum of every sponsorship contribution.
    pub sponsorship_total: i128,
    /// `ticket_revenue + sponsorship_total` — everything the event ever took in
    /// through the contract balance.
    pub total_collected: i128,
    /// Sum of every payout disbursed from the event balance.
    pub total_paid_out: i128,
    /// Funds still held by the contract for this event.
    pub balance: i128,
    /// Sum of every refund claimed via `claim_ticket_refund` /
    /// `claim_sponsorship_refund` after a cancellation.
    pub refunded_total: i128,
    /// Sum of every resale royalty paid directly to the organizer.
    /// These payments flow peer-to-peer and never touch `balance`, but are
    /// recorded here so the full financial picture of the event is visible.
    pub royalty_total: i128,
    /// Sum of every sponsor revenue share claimed via `claim_sponsor_revenue`.
    /// These are peer-to-peer payments (sponsor → organizer) and are tracked
    /// in a separate ledger from organizer payouts, so sponsor claims do not
    /// compete with organizer payouts for the `MAX_PAYOUTS` cap.
    pub sponsor_revenue_total: i128,
}

// ─── Storage keys ─────────────────────────────────────────────────────────────

#[contracttype]
pub enum DataKey {
    /// The admin address configured during `initialize`.
    Admin,
    /// The USDC token contract address configured during `initialize`.
    Token,
    /// Monotonic counter used to assign the next event's ID.
    EventCounter,
    /// The `Event` struct for a given event ID.
    Event(u32),
    /// The `Vec<TicketTier>` for a given event ID.
    Tiers(u32),
    /// Monotonic counter used to assign the next ticket ID, per event.
    TicketCounter(u32),
    /// The `Ticket` struct for a given (event ID, ticket ID) pair.
    Ticket(u32, u32),
    /// The `Vec<Sponsorship>` recorded for a given event ID.
    Sponsorships(u32),
    /// The `Vec<Payout>` disbursed for a given event ID.
    Payouts(u32),
    /// The list of event IDs created by a given organizer address.
    OrganizerEvents(Address),
    /// Whether the contract is currently in an emergency-halted state.
    Paused,
    /// The `ResaleRules` configured for a given event ID, if any.
    ResaleRules(u32),
    /// The `Vec<Royalty>` recorded for a given event ID.
    Royalties(u32),
    /// The `Vec<Payout>` disbursed from the event balance, read by
    /// `get_event_summary` and enforced by `MAX_PAYOUTS`.
    Payouts(u32),
    /// The sponsor revenue shares claimed via `claim_sponsor_revenue`,
    /// each entry is the basis-point share amount routed to the organizer.
    /// This is a separate ledger from organizer payouts so that sponsor claims
    /// do not compete with organizer payouts for the `MAX_PAYOUTS` cap.
    SponsorRevenues(u32),
    /// Set once a cancelled event's ticket has been refunded, per (event ID, ticket ID).
    TicketRefunded(u32, u32),
    /// Number of tickets owned by an address for an event tier.
    TierBuyerCount(u32, u32, Address),
    /// Set once a sponsor has claimed their refund from a cancelled event.
    SponsorRefunded(u32, Address),
    /// Set once a sponsor has claimed their ticket-revenue share.
    SponsorRevenueClaimed(u32, Address),
    /// Whether the sponsor revenue residual for this event has been withdrawn.
    SponsorResidualWithdrawn,
    /// Running total refunded for an event via claim_ticket_refund /
    /// claim_sponsorship_refund. Read by get_event_summary.
    RefundedTotal(u32),
    /// Proposed new admin address for the two-step admin transfer flow.
    ProposedAdmin,
    /// Whether a specific event is paused by its organizer, independent of
    /// the contract-wide `Paused` flag.
    EventPaused(u32),
}

fn require_not_paused(env: &Env) -> Result<(), Error> {
    if env
        .storage()
        .instance()
        .get(&DataKey::Paused)
        .unwrap_or(false)
    {
        return Err(Error::ContractPaused);
    }
    Ok(())
}

/// Checks the per-event pause flag, independent of the contract-wide pause
/// checked by `require_not_paused`.
fn require_event_not_paused(env: &Env, event_id: u32) -> Result<(), Error> {
    if env
        .storage()
        .persistent()
        .get(&DataKey::EventPaused(event_id))
        .unwrap_or(false)
    {
        return Err(Error::EventPaused);
    }
    Ok(())
}

/// Adds `amount` to the event's running refunded total, read back by
/// `get_event_summary` so its audit invariant holds after a cancellation.
fn bump_refunded_total(env: &Env, event_id: u32, amount: i128) {
    let key = DataKey::RefundedTotal(event_id);
    let current: i128 = env.storage().persistent().get(&key).unwrap_or(0);
    env.storage().persistent().set(&key, &(current + amount));
}

fn increment_tier_buyer_count(
    env: &Env,
    event_id: u32,
    tier_index: u32,
    owner: &Address,
) -> Result<(), Error> {
    let key = DataKey::TierBuyerCount(event_id, tier_index, owner.clone());
    let count: u32 = env.storage().persistent().get(&key).unwrap_or(0);
    let updated = count.checked_add(1).ok_or(Error::MaxPerBuyerExceeded)?;
    env.storage().persistent().set(&key, &updated);
    bump_ttl(env, &key);
    Ok(())
}

fn decrement_tier_buyer_count(env: &Env, event_id: u32, ticket: &Ticket, owner: &Address) {
    let key = DataKey::TierBuyerCount(event_id, ticket.tier_index, owner.clone());
    let count: u32 = env.storage().persistent().get(&key).unwrap_or(0);
    if count > 0 {
        env.storage().persistent().set(&key, &(count - 1));
        bump_ttl(env, &key);
    }
}

fn transfer_ticket_ownership(
    env: &Env,
    event_id: u32,
    ticket_id: u32,
    ticket: &mut Ticket,
    to: &Address,
) -> Result<(), Error> {
    let from = ticket.owner.clone();
    decrement_tier_buyer_count(env, event_id, ticket, &from);
    // Cap purchases only: do not increment the recipient's buyer count for
    // transfers or resales. The max_per_buyer limit applies to tickets
    // purchased via `buy_tickets`, not to gifts or resales. The recipient's
    // existing count is left unchanged so a gift/resale to a recipient at their
    // cap succeeds deliberately rather than failing with MaxPerBuyerExceeded.
    ticket.owner = to.clone();
    env.storage()
        .persistent()
        .set(&DataKey::Ticket(event_id, ticket_id), ticket);
    bump_ttl(env, &DataKey::Ticket(event_id, ticket_id));
    Ok(())
}

/// Shared body of `payout` and `batch_payout`. Callers handle the pause check
/// and `organizer.require_auth()` once, before calling this per recipient.
fn payout_inner(
    env: &Env,
    organizer: &Address,
    event_id: u32,
    recipient: &Address,
    amount: i128,
) -> Result<(), Error> {
    let mut event: Event = env
        .storage()
        .persistent()
        .get(&DataKey::Event(event_id))
        .ok_or(Error::EventNotFound)?;

    if event.organizer != *organizer {
        return Err(Error::Unauthorized);
    }
    if event.status != EventStatus::Ended {
        return Err(Error::EventNotEnded);
    }
    if amount <= 0 {
        return Err(Error::InvalidAmount);
    }
    if amount > event.balance {
        return Err(Error::InsufficientBalance);
    }

    let token_addr: Address = env
        .storage()
        .instance()
        .get(&DataKey::Token)
        .ok_or(Error::NotInitialized)?;

    let mut payouts: Vec<Payout> = env
        .storage()
        .persistent()
        .get(&DataKey::Payouts(event_id))
        .unwrap_or_else(|| Vec::new(env));
    if payouts.len() >= MAX_PAYOUTS {
        return Err(Error::TooManyPayouts);
    }

    // Deduct from event balance and persist.
    event.balance = event
        .balance
        .checked_sub(amount)
        .ok_or(Error::InsufficientBalance)?;
    env.storage()
        .persistent()
        .set(&DataKey::Event(event_id), &event);

    // Record disbursement.
    payouts.push_back(Payout {
        recipient: recipient.clone(),
        amount,
    });
    env.storage()
        .persistent()
        .set(&DataKey::Payouts(event_id), &payouts);

    // Transfer USDC from contract to recipient.
    TokenClient::new(env, &token_addr).transfer(
        &env.current_contract_address(),
        recipient,
        &amount,
    );
    #[allow(deprecated)]
    env.events().publish(
        (Symbol::new(env, "payout_disbursed"),),
        (event_id, recipient.clone(), amount),
    );

    Ok(())
}

fn claim_ticket_refund_inner(
    env: &Env,
    owner: &Address,
    event_id: u32,
    ticket_id: u32,
) -> Result<i128, Error> {
    let mut event: Event = env
        .storage()
        .persistent()
        .get(&DataKey::Event(event_id))
        .ok_or(Error::EventNotFound)?;
    if event.status != EventStatus::Cancelled {
        return Err(Error::EventNotCancelled);
    }

    let ticket: Ticket = env
        .storage()
        .persistent()
        .get(&DataKey::Ticket(event_id, ticket_id))
        .ok_or(Error::TicketNotFound)?;
    if ticket.owner != *owner {
        return Err(Error::NotOwner);
    }
    if ticket.redeemed {
        return Err(Error::AlreadyRedeemed);
    }
    let refunded_key = DataKey::TicketRefunded(event_id, ticket_id);
    if env.storage().persistent().has(&refunded_key) {
        return Err(Error::AlreadyRefunded);
    }

    let tiers: Vec<TicketTier> = env
        .storage()
        .persistent()
        .get(&DataKey::Tiers(event_id))
        .ok_or(Error::TiersNotFound)?;
    let amount = tiers
        .get(ticket.tier_index)
        .ok_or(Error::TiersNotFound)?
        .price;
    if amount > event.balance {
        return Err(Error::InsufficientBalance);
    }
    let token_addr: Address = env
        .storage()
        .instance()
        .get(&DataKey::Token)
        .ok_or(Error::NotInitialized)?;

    env.storage().persistent().set(&refunded_key, &true);
    bump_ttl(env, &refunded_key);
    bump_refunded_total(env, event_id, amount);
    bump_ttl(env, &DataKey::RefundedTotal(event_id));
    event.balance = event
        .balance
        .checked_sub(amount)
        .ok_or(Error::InsufficientBalance)?;
    env.storage()
        .persistent()
        .set(&DataKey::Event(event_id), &event);

    TokenClient::new(env, &token_addr).transfer(&env.current_contract_address(), owner, &amount);
    #[allow(deprecated)]
    env.events().publish(
        (
            String::from_str(env, "TicketRefundClaimed"),
            event_id,
            ticket_id,
        ),
        (owner.clone(), amount),
    );
    Ok(amount)
}

// ─── Contract ─────────────────────────────────────────────────────────────────

#[contract]
pub struct NovaEventsContract;

#[contractimpl]
impl NovaEventsContract {
    /// Returns the contract's semantic version as a publicly readable string.
    pub fn get_contract_version(env: Env) -> String {
        String::from_str(&env, CONTRACT_VERSION)
    }

    /// Returns the contract's hardcoded public input bounds.
    pub fn get_limits(_env: Env) -> ContractLimits {
        ContractLimits {
            max_tiers: MAX_TIERS,
            max_sponsorships: MAX_SPONSORSHIPS,
            max_payouts: MAX_PAYOUTS,
            max_royalties: MAX_ROYALTIES,
            max_events_per_organizer: MAX_EVENTS_PER_ORGANIZER,
            max_name_len: MAX_NAME_LEN,
            max_description_len: MAX_DESCRIPTION_LEN,
            max_venue_len: MAX_VENUE_LEN,
        }
    }

    /// One-time setup: authorize an admin and record the USDC token contract address.
    ///
    /// What it does:
    /// - Stores the admin address and USDC token contract address in instance storage.
    /// - Initializes the event counter to 0.
    ///
    /// Who may call:
    /// - Any caller, but the `admin` address passed must authorize the call (via `require_auth`).
    ///
    /// Errors:
    /// - `AlreadyInitialized` if the contract has already been initialised.
    pub fn initialize(env: Env, admin: Address, token: Address) -> Result<(), Error> {
        admin.require_auth();

        if env.storage().instance().has(&DataKey::Token) {
            return Err(Error::AlreadyInitialized);
        }
        env.storage().instance().set(&DataKey::Admin, &admin);
        env.storage().instance().set(&DataKey::Token, &token);
        env.storage().instance().set(&DataKey::EventCounter, &0u32);
        #[allow(deprecated)]
        env.events().publish(
            (String::from_str(&env, "ContractInitialized"), admin),
            token,
        );
        Ok(())
    }

    /// Emergency halt for all state-changing contract functions.
    ///
    /// What it does:
    /// - Sets the global paused flag to true. Used to prevent state-changing calls while paused.
    ///
    /// Who may call:
    /// - Only the configured admin (the `admin` parameter must authorize the call and match stored admin).
    ///
    /// Errors:
    /// - `NotInitialized` if the contract hasn't been initialized.
    /// - `Unauthorized` if the provided `admin` doesn't match the recorded admin.
    pub fn pause(env: Env, admin: Address) -> Result<(), Error> {
        admin.require_auth();
        let current_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::NotInitialized)?;
        if admin != current_admin {
            return Err(Error::Unauthorized);
        }
        env.storage().instance().set(&DataKey::Paused, &true);
        #[allow(deprecated)]
        env.events()
            .publish((String::from_str(&env, "ContractPaused"), admin), ());
        Ok(())
    }

    /// Resumes normal contract operations after an emergency halt.
    /// Callable only by the registered admin.
    pub fn unpause(env: Env, admin: Address) -> Result<(), Error> {
        admin.require_auth();
        let current_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::NotInitialized)?;
        if admin != current_admin {
            return Err(Error::Unauthorized);
        }
        env.storage().instance().set(&DataKey::Paused, &false);
        #[allow(deprecated)]
        env.events()
            .publish((Symbol::new(&env, "unpaused"),), (admin,));
        Ok(())
    }

    /// Returns whether the contract is currently paused.
    pub fn is_paused(env: Env) -> bool {
        env.storage()
            .instance()
            .get(&DataKey::Paused)
            .unwrap_or(false)
    }

    /// Pauses a single event, blocking `buy_tickets`, `sponsor_event`, and
    /// `resell_ticket` on it, independent of the contract-wide pause.
    ///
    /// Who may call:
    /// - Only the event's organizer.
    ///
    /// Errors:
    /// - `EventNotFound`, `Unauthorized`.
    pub fn pause_event(env: Env, organizer: Address, event_id: u32) -> Result<(), Error> {
        organizer.require_auth();
        let event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;
        if event.organizer != organizer {
            return Err(Error::Unauthorized);
        }
        env.storage()
            .persistent()
            .set(&DataKey::EventPaused(event_id), &true);
        Ok(())
    }

    /// Resumes an event paused via `pause_event`.
    ///
    /// Who may call:
    /// - Only the event's organizer.
    ///
    /// Errors:
    /// - `EventNotFound`, `Unauthorized`.
    pub fn unpause_event(env: Env, organizer: Address, event_id: u32) -> Result<(), Error> {
        organizer.require_auth();
        let event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;
        if event.organizer != organizer {
            return Err(Error::Unauthorized);
        }
        env.storage()
            .persistent()
            .set(&DataKey::EventPaused(event_id), &false);
        Ok(())
    }

    /// Returns whether a specific event is paused by its organizer.
    pub fn is_event_paused(env: Env, event_id: u32) -> bool {
        env.storage()
            .persistent()
            .get(&DataKey::EventPaused(event_id))
            .unwrap_or(false)
    }

    /// Organizer creates a new event with one or more ticket tiers and returns the new event ID.
    ///
    /// What it does:
    /// - Validates input (non-empty name/description/venue, positive funding goal, tiers present and valid).
    /// - Persists the Event, Tiers, TicketCounter and Sponsorships storage entries.
    /// - Increments the event counter and returns the created event ID.
    ///
    /// Who may call:
    /// - The organizer address passed must authorize the call (`organizer.require_auth()`).
    ///
    /// Errors:
    /// - `NoTiers`, `TooManyTiers`, `InvalidFundingGoal`, `EmptyName`, `EmptyDescription`,
    ///   `EmptyVenue`, `DateInPast`, `InvalidTierPrice`, `InvalidTierSupply`,
    ///   and `ContractPaused` (via require_not_paused).
    #[allow(clippy::too_many_arguments)]
    pub fn create_event(
        env: Env,
        organizer: Address,
        name: String,
        description: String,
        venue: String,
        date_unix: u64,
        funding_goal: i128,
        tiers: Vec<TierInput>,
    ) -> Result<u32, Error> {
        require_not_paused(&env)?;
        organizer.require_auth();

        if tiers.is_empty() {
            return Err(Error::NoTiers);
        }
        if tiers.len() > MAX_TIERS {
            return Err(Error::TooManyTiers);
        }
        if funding_goal <= 0 {
            return Err(Error::InvalidFundingGoal);
        }
        if name.is_empty() {
            return Err(Error::EmptyName);
        }
        if name.len() > MAX_NAME_LEN {
            return Err(Error::NameTooLong);
        }
        if description.is_empty() {
            return Err(Error::EmptyDescription);
        }
        if description.len() > MAX_DESCRIPTION_LEN {
            return Err(Error::DescriptionTooLong);
        }
        if venue.is_empty() {
            return Err(Error::EmptyVenue);
        }
        if venue.len() > MAX_VENUE_LEN {
            return Err(Error::VenueTooLong);
        }
        if date_unix < env.ledger().timestamp() {
            return Err(Error::DateInPast);
        }
        for t in tiers.iter() {
            if t.price <= 0 {
                return Err(Error::InvalidTierPrice);
            }
            if t.supply_cap == 0 {
                return Err(Error::InvalidTierSupply);
            }
            if t.name.is_empty() {
                return Err(Error::EmptyTierName);
            }
        }

        // Enforce per-organizer event cap before touching any storage.
        let organizer_events_preview: Vec<u32> = env
            .storage()
            .persistent()
            .get(&DataKey::OrganizerEvents(organizer.clone()))
            .unwrap_or_else(|| Vec::new(&env));
        if organizer_events_preview.len() >= MAX_EVENTS_PER_ORGANIZER {
            return Err(Error::TooManyEvents);
        }

        let event_id: u32 = env
            .storage()
            .instance()
            .get(&DataKey::EventCounter)
            .unwrap_or(0);
        let next_event_id = event_id.checked_add(1).ok_or(Error::TooManyEvents)?;
        env.storage()
            .instance()
            .set(&DataKey::EventCounter, &next_event_id);

        let organizer_clone = organizer.clone();
        let event_name = name.clone();

        env.storage().persistent().set(
            &DataKey::Event(event_id),
            &Event {
                organizer,
                name,
                description,
                venue,
                date_unix,
                funding_goal,
                balance: 0,
                status: EventStatus::Active,
            },
        );

        // Maintain a reverse index from organizer to their event IDs so
        // get_events_by_organizer doesn't have to scan every event.
        let mut organizer_events: Vec<u32> = env
            .storage()
            .persistent()
            .get(&DataKey::OrganizerEvents(organizer_clone.clone()))
            .unwrap_or_else(|| Vec::new(&env));
        organizer_events.push_back(event_id);
        env.storage().persistent().set(
            &DataKey::OrganizerEvents(organizer_clone.clone()),
            &organizer_events,
        );

        let mut tier_list: Vec<TicketTier> = Vec::new(&env);
        for t in tiers.iter() {
            tier_list.push_back(TicketTier {
                name: t.name,
                price: t.price,
                supply_cap: t.supply_cap,
                tickets_sold: 0,
                max_per_buyer: t.max_per_buyer,
            });
        }
        env.storage()
            .persistent()
            .set(&DataKey::Tiers(event_id), &tier_list);
        env.storage()
            .persistent()
            .set(&DataKey::TicketCounter(event_id), &0u32);

        let empty_s: Vec<Sponsorship> = Vec::new(&env);
        env.storage()
            .persistent()
            .set(&DataKey::Sponsorships(event_id), &empty_s);

        bump_ttl(&env, &DataKey::Event(event_id));
        bump_ttl(&env, &DataKey::OrganizerEvents(organizer_clone.clone()));
        bump_ttl(&env, &DataKey::Tiers(event_id));
        bump_ttl(&env, &DataKey::TicketCounter(event_id));
        bump_ttl(&env, &DataKey::Sponsorships(event_id));

        #[allow(deprecated)]
        env.events().publish(
            (Symbol::new(&env, "event_created"),),
            (event_id, organizer_clone, event_name),
        );

        Ok(event_id)
    }

    /// Organizer corrects an event's name, description, venue, or date after creation.
    ///
    /// What it does:
    /// - Reuses `create_event`'s validation (non-empty strings, date not in the past).
    /// - Blocked once any tier has sold at least one ticket, so details can't
    ///   change out from under a buyer who already paid based on them.
    ///
    /// Who may call:
    /// - Only the event's organizer.
    ///
    /// Errors:
    /// - `ContractPaused`, `EventNotFound`, `Unauthorized`, `TiersNotFound`,
    /// - `EventDetailsLocked` if any tier has `tickets_sold > 0`.
    /// - `EmptyName`, `EmptyDescription`, `EmptyVenue`, `DateInPast`.
    pub fn update_event_details(
        env: Env,
        organizer: Address,
        event_id: u32,
        name: String,
        description: String,
        venue: String,
        date_unix: u64,
    ) -> Result<(), Error> {
        require_not_paused(&env)?;
        organizer.require_auth();

        let mut event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;
        if event.organizer != organizer {
            return Err(Error::Unauthorized);
        }
        if event.status != EventStatus::Active {
            return Err(Error::EventNotActive);
        }

        let tiers: Vec<TicketTier> = env
            .storage()
            .persistent()
            .get(&DataKey::Tiers(event_id))
            .ok_or(Error::TiersNotFound)?;
        for i in 0..tiers.len() {
            if tiers.get(i).unwrap().tickets_sold > 0 {
                return Err(Error::EventDetailsLocked);
            }
        }

        if name.is_empty() {
            return Err(Error::EmptyName);
        }
        if name.len() > MAX_NAME_LEN {
            return Err(Error::NameTooLong);
        }
        if description.is_empty() {
            return Err(Error::EmptyDescription);
        }
        if description.len() > MAX_DESCRIPTION_LEN {
            return Err(Error::DescriptionTooLong);
        }
        if venue.is_empty() {
            return Err(Error::EmptyVenue);
        }
        if venue.len() > MAX_VENUE_LEN {
            return Err(Error::VenueTooLong);
        }
        if date_unix < env.ledger().timestamp() {
            return Err(Error::DateInPast);
        }

        event.name = name;
        event.description = description;
        event.venue = venue;
        event.date_unix = date_unix;
        env.storage()
            .persistent()
            .set(&DataKey::Event(event_id), &event);
        bump_ttl(&env, &DataKey::Event(event_id));

        #[allow(deprecated)]
        env.events()
            .publish((Symbol::new(&env, "event_updated"),), (event_id,));
        Ok(())
    }

    /// Buyer purchases multiple tickets in a given tier, transferring USDC to the contract.
    ///
    /// What it does:
    /// - Validates event/tier/quantity and updates tier sold counts, ticket records, and event balance.
    /// - Transfers USDC from buyer to the contract.
    ///
    /// Who may call:
    /// - The buyer address passed must authorize the call (`buyer.require_auth()`).
    ///
    /// Errors:
    /// - `ContractPaused`, `EventPaused` (the event itself was paused via
    ///   `pause_event`, independent of the contract-wide pause),
    ///   `InvalidAmount`, `EventNotFound`, `EventNotActive`, `TiersNotFound`,
    ///   `InvalidTier`, `TierSoldOut`, `InvalidAmount` (on arithmetic overflow), `NotInitialized`
    ///   (if token address missing).
    pub fn buy_tickets(
        env: Env,
        buyer: Address,
        event_id: u32,
        tier_index: u32,
        quantity: u32,
    ) -> Result<Vec<u32>, Error> {
        require_not_paused(&env)?;
        require_event_not_paused(&env, event_id)?;
        buyer.require_auth();

        if quantity == 0 {
            return Err(Error::InvalidAmount);
        }

        let mut event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;
        if event.status != EventStatus::Active {
            return Err(Error::EventNotActive);
        }

        let tiers: Vec<TicketTier> = env
            .storage()
            .persistent()
            .get(&DataKey::Tiers(event_id))
            .ok_or(Error::TiersNotFound)?;
        if tier_index >= tiers.len() {
            return Err(Error::InvalidTier);
        }

        let tier: TicketTier = tiers.get(tier_index).unwrap();
        // Use checked_add to guard against u32 overflow when combining two
        // caller-controlled values. An overflow here is treated the same as
        // "sold out" because the tier cannot meaningfully hold that many tickets.
        let new_sold = tier
            .tickets_sold
            .checked_add(quantity)
            .ok_or(Error::TierSoldOut)?;
        if new_sold > tier.supply_cap {
            return Err(Error::TierSoldOut);
        }

        let buyer_count_key = DataKey::TierBuyerCount(event_id, tier_index, buyer.clone());
        let buyer_count: u32 = env
            .storage()
            .persistent()
            .get(&buyer_count_key)
            .unwrap_or(0);
        let new_buyer_count = buyer_count
            .checked_add(quantity)
            .ok_or(Error::MaxPerBuyerExceeded)?;
        if tier
            .max_per_buyer
            .is_some_and(|max_per_buyer| new_buyer_count > max_per_buyer)
        {
            return Err(Error::MaxPerBuyerExceeded);
        }

        let total_price = tier
            .price
            .checked_mul(quantity as i128)
            .ok_or(Error::InvalidAmount)?;
        let token_addr: Address = env
            .storage()
            .instance()
            .get(&DataKey::Token)
            .ok_or(Error::NotInitialized)?;

        // Rebuild tiers with updated sold count for the purchased tier.
        let mut updated: Vec<TicketTier> = Vec::new(&env);
        for i in 0..tiers.len() {
            let t: TicketTier = tiers.get(i).unwrap();
            if i == tier_index {
                updated.push_back(TicketTier {
                    name: t.name,
                    price: t.price,
                    supply_cap: t.supply_cap,
                    // new_sold was already validated above via checked_add.
                    tickets_sold: new_sold,
                    max_per_buyer: t.max_per_buyer,
                });
            } else {
                updated.push_back(t);
            }
        }
        env.storage()
            .persistent()
            .set(&DataKey::Tiers(event_id), &updated);
        bump_ttl(&env, &DataKey::Tiers(event_id));
        env.storage()
            .persistent()
            .set(&buyer_count_key, &new_buyer_count);
        bump_ttl(&env, &buyer_count_key);

        event.balance = event
            .balance
            .checked_add(total_price)
            .ok_or(Error::InvalidAmount)?;
        env.storage()
            .persistent()
            .set(&DataKey::Event(event_id), &event);

        let starting_ticket_id: u32 = env
            .storage()
            .persistent()
            .get(&DataKey::TicketCounter(event_id))
            .unwrap_or(0);
        let next_ticket_id = starting_ticket_id
            .checked_add(quantity)
            .ok_or(Error::TierSoldOut)?;
        env.storage()
            .persistent()
            .set(&DataKey::TicketCounter(event_id), &next_ticket_id);

        let mut ticket_ids: Vec<u32> = Vec::new(&env);
        for offset in 0..quantity {
            let ticket_id = starting_ticket_id
                .checked_add(offset)
                .ok_or(Error::TierSoldOut)?;
            env.storage().persistent().set(
                &DataKey::Ticket(event_id, ticket_id),
                &Ticket {
                    event_id,
                    tier_index,
                    owner: buyer.clone(),
                    redeemed: false,
                },
            );
            bump_ttl(&env, &DataKey::Ticket(event_id, ticket_id));
            ticket_ids.push_back(ticket_id);
        }

        TokenClient::new(&env, &token_addr).transfer(
            &buyer,
            env.current_contract_address(),
            &total_price,
        );

        #[allow(deprecated)]
        env.events().publish(
            (Symbol::new(&env, "tickets_purchased"),),
            (event_id, tier_index, buyer, quantity, ticket_ids.clone()),
        );
        Ok(ticket_ids)
    }

    /// Buyer purchases a ticket in a given tier.
    /// Transfers `tier.price` USDC from buyer to this contract.
    /// Returns the new ticket ID.
    pub fn buy_ticket(
        env: Env,
        buyer: Address,
        event_id: u32,
        tier_index: u32,
    ) -> Result<u32, Error> {
        let ticket_ids = Self::buy_tickets(env, buyer, event_id, tier_index, 1)?;
        Ok(ticket_ids.get(0).unwrap())
    }

    /// Organizer checks in (redeems) a ticket at the door.
    ///
    /// What it does:
    /// - Marks a ticket as redeemed on-chain.
    ///
    /// Who may call:
    /// - Only the event's organizer (the `organizer` parameter must authorize the call).
    ///
    /// Errors:
    /// - `ContractPaused`, `NotInitialized` (if event missing/other storage issues),
    /// - `EventNotFound`, `Unauthorized`, `EventNotActive` (event is
    ///   `Cancelled` — its tickets were already refunded, not attended;
    ///   `Active` and `Ended` both allow check-in, since closing ticket
    ///   sales must not also close the door), `TicketNotFound`,
    ///   `AlreadyRedeemed`.
    pub fn redeem_ticket(
        env: Env,
        organizer: Address,
        event_id: u32,
        ticket_id: u32,
    ) -> Result<(), Error> {
        require_not_paused(&env)?;
        organizer.require_auth();

        let event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;
        if event.organizer != organizer {
            return Err(Error::Unauthorized);
        }
        if event.status == EventStatus::Cancelled {
            return Err(Error::EventNotActive);
        }

        let mut ticket: Ticket = env
            .storage()
            .persistent()
            .get(&DataKey::Ticket(event_id, ticket_id))
            .ok_or(Error::TicketNotFound)?;
        if ticket.redeemed {
            return Err(Error::AlreadyRedeemed);
        }

        ticket.redeemed = true;
        env.storage()
            .persistent()
            .set(&DataKey::Ticket(event_id, ticket_id), &ticket);
        bump_ttl(&env, &DataKey::Ticket(event_id, ticket_id));
        #[allow(deprecated)]
        env.events().publish(
            (
                String::from_str(&env, "TicketRedeemed"),
                (event_id, ticket_id),
            ),
            organizer,
        );
        Ok(())
    }

    /// Organizer closes an event, transitioning it from `Active` to `Ended`.
    /// Blocks further ticket purchases and sponsorships, and is the
    /// prerequisite for `payout`.
    pub fn end_event(env: Env, organizer: Address, event_id: u32) -> Result<(), Error> {
        require_not_paused(&env)?;
        organizer.require_auth();

        let mut event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;
        if event.organizer != organizer {
            return Err(Error::Unauthorized);
        }
        if event.status != EventStatus::Active {
            return Err(Error::EventNotActive);
        }

        event.status = EventStatus::Ended;
        env.storage()
            .persistent()
            .set(&DataKey::Event(event_id), &event);
        bump_ttl(&env, &DataKey::Event(event_id));
        #[allow(deprecated)]
        env.events()
            .publish((String::from_str(&env, "EventEnded"), event_id), organizer);
        Ok(())
    }

    /// Organizer cancels an `Active` or `Ended` event.
    ///
    /// Only marks the event `Cancelled`; the collected funds stay in the
    /// contract and each party withdraws their own refund with
    /// `claim_ticket_refund` or `claim_sponsorship_refund`. Pushing every
    /// refund from here would do work proportional to the event's size in
    /// one transaction, which stops fitting Stellar's per-transaction limits
    /// for any sizeable event (issue #109).
    ///
    /// Errors:
    /// - `ContractPaused`, `EventNotFound`, `Unauthorized`,
    /// - `EventNotActive` if the event is already `Cancelled`.
    pub fn cancel_event(env: Env, organizer: Address, event_id: u32) -> Result<(), Error> {
        require_not_paused(&env)?;
        organizer.require_auth();

        let mut event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;
        if event.organizer != organizer {
            return Err(Error::Unauthorized);
        }
        if event.status != EventStatus::Active && event.status != EventStatus::Ended {
            return Err(Error::EventNotActive);
        }

        event.status = EventStatus::Cancelled;
        env.storage()
            .persistent()
            .set(&DataKey::Event(event_id), &event);
        bump_ttl(&env, &DataKey::Event(event_id));
        #[allow(deprecated)]
        env.events().publish(
            (String::from_str(&env, "EventCancelled"), event_id),
            organizer,
        );
        Ok(())
    }

    /// Owner of a ticket for a `Cancelled` event withdraws its tier price.
    ///
    /// The refund goes to whoever owns the ticket now (tickets can't change
    /// hands once an event is cancelled). A ticket checked in before the
    /// cancellation was used, so it isn't refunded. Each ticket is refunded
    /// at most once.
    ///
    /// Returns the amount refunded, in USDC stroops.
    ///
    /// Errors:
    /// - `ContractPaused`, `EventNotFound`, `TicketNotFound`, `NotInitialized`,
    /// - `EventNotCancelled` if the event isn't `Cancelled`,
    /// - `NotOwner` if `owner` doesn't own the ticket,
    /// - `AlreadyRedeemed` if the ticket was checked in,
    /// - `AlreadyRefunded` if the refund was already claimed.
    pub fn claim_ticket_refund(
        env: Env,
        owner: Address,
        event_id: u32,
        ticket_id: u32,
    ) -> Result<i128, Error> {
        require_not_paused(&env)?;
        owner.require_auth();

        claim_ticket_refund_inner(&env, &owner, event_id, ticket_id)
    }

    /// Refunds a batch of tickets owned by `owner` for a cancelled event.
    ///
    /// Fails the entire call if any ticket cannot be refunded; transaction
    /// atomicity ensures earlier refunds in the batch are rolled back.
    /// An empty list returns zero.
    pub fn batch_claim_ticket_refunds(
        env: Env,
        owner: Address,
        event_id: u32,
        ticket_ids: Vec<u32>,
    ) -> Result<i128, Error> {
        require_not_paused(&env)?;
        owner.require_auth();

        let mut total_refunded = 0_i128;
        for i in 0..ticket_ids.len() {
            let ticket_id = ticket_ids.get(i).unwrap();
            let amount = claim_ticket_refund_inner(&env, &owner, event_id, ticket_id)?;
            total_refunded = total_refunded
                .checked_add(amount)
                .ok_or(Error::InvalidAmount)?;
        }
        Ok(total_refunded)
    }

    /// Sponsor of a `Cancelled` event withdraws everything they contributed,
    /// summed across all their sponsorships, in a single claim.
    ///
    /// Returns the amount refunded, in USDC stroops.
    ///
    /// Errors:
    /// - `ContractPaused`, `EventNotFound`, `NotInitialized`,
    /// - `EventNotCancelled` if the event isn't `Cancelled`,
    /// - `AlreadyRefunded` if this sponsor already claimed,
    /// - `NoRefundDue` if `sponsor` never sponsored this event.
    pub fn claim_sponsorship_refund(
        env: Env,
        sponsor: Address,
        event_id: u32,
    ) -> Result<i128, Error> {
        require_not_paused(&env)?;
        sponsor.require_auth();

        let mut event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;
        if event.status != EventStatus::Cancelled {
            return Err(Error::EventNotCancelled);
        }
        let refunded_key = DataKey::SponsorRefunded(event_id, sponsor.clone());
        if env.storage().persistent().has(&refunded_key) {
            return Err(Error::AlreadyRefunded);
        }

        let sponsorships: Vec<Sponsorship> = env
            .storage()
            .persistent()
            .get(&DataKey::Sponsorships(event_id))
            .unwrap_or_else(|| Vec::new(&env));
        let mut amount: i128 = 0;
        for s in sponsorships.iter() {
            if s.sponsor == sponsor {
                amount += s.amount;
            }
        }
        if amount == 0 {
            return Err(Error::NoRevenueDue);
        }
        if amount > event.balance {
            return Err(Error::InsufficientBalance);
        }
        let token_addr: Address = env
            .storage()
            .instance()
            .get(&DataKey::Token)
            .ok_or(Error::NotInitialized)?;

        env.storage().persistent().set(&refunded_key, &true);
        bump_ttl(&env, &refunded_key);
        bump_refunded_total(&env, event_id, amount);
        bump_ttl(&env, &DataKey::RefundedTotal(event_id));
        event.balance = event
            .balance
            .checked_sub(amount)
            .ok_or(Error::InsufficientBalance)?;
        env.storage()
            .persistent()
            .set(&DataKey::Event(event_id), &event);

        TokenClient::new(&env, &token_addr).transfer(
            &env.current_contract_address(),
            &sponsor,
            &amount,
        );
        #[allow(deprecated)]
        env.events().publish(
            (String::from_str(&env, "SponsorshipRefundClaimed"), event_id),
            (sponsor, amount),
        );
        Ok(amount)
    }

    /// Returns whether a ticket's refund has already been claimed via
    /// `claim_ticket_refund`. False for a ticket on an event that was never
    /// cancelled, or that hasn't had its refund claimed yet.
    pub fn is_ticket_refunded(env: Env, event_id: u32, ticket_id: u32) -> bool {
        env.storage()
            .persistent()
            .has(&DataKey::TicketRefunded(event_id, ticket_id))
    }

    /// Returns whether a sponsor's refund has already been claimed via
    /// `claim_sponsorship_refund`. False for an event that was never
    /// cancelled, or that this sponsor hasn't claimed a refund from yet.
    pub fn is_sponsor_refunded(env: Env, event_id: u32, sponsor: Address) -> bool {
        env.storage()
            .persistent()
            .has(&DataKey::SponsorRefunded(event_id, sponsor))
    }

    /// Transfer ticket ownership from the current owner to a new address.
    ///
    /// This is a thin wrapper around `resell_ticket` with a zero price, so all
    /// validation and ownership-update logic lives in one place. A zero price
    /// is always a free transfer, whether or not the organizer has configured
    /// resale rules for the event: resale rules cap what a *paid* resale may
    /// charge, they don't block a free gift. No USDC moves, only
    /// `ticket.owner` is updated.
    ///
    /// The `max_per_buyer` per-tier limit applies only to tickets purchased
    /// via `buy_tickets`; it does not restrict free gifts or paid resales.
    /// A transfer or resale to an address at its `max_per_buyer` cap succeeds
    /// deliberately, since the recipient never purchased the ticket from the
    /// contract.
    ///
    /// Rules enforced (delegated to `resell_ticket`):
    /// - `from` must be the current ticket owner and must authorize the call.
    /// - The event must not be `Cancelled` or `Ended`.
    /// - The ticket must not have been redeemed already.
    /// - `to` must differ from `from`.
    pub fn transfer_ticket(
        env: Env,
        from: Address,
        event_id: u32,
        ticket_id: u32,
        to: Address,
    ) -> Result<(), Error> {
        Self::resell_ticket(env, from, event_id, ticket_id, to, 0)
    }

    /// Organizer sets (or replaces) the resale rules for an event: a maximum
    /// resale price and a royalty percentage taken from every paid resale
    /// via `resell_ticket`.
    ///
    /// Who may call:
    /// - Only the event's organizer.
    ///
    /// Errors:
    /// - `ContractPaused`, `EventNotFound`, `Unauthorized`,
    /// - `InvalidMaxResalePrice` if `max_price` is not positive.
    /// - `InvalidRoyaltyBps` if `royalty_bps` exceeds 10_000 (100%).
    pub fn set_resale_rules(
        env: Env,
        organizer: Address,
        event_id: u32,
        max_price: i128,
        royalty_bps: u32,
    ) -> Result<(), Error> {
        require_not_paused(&env)?;
        organizer.require_auth();

        let event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;
        if event.organizer != organizer {
            return Err(Error::Unauthorized);
        }
        if event.status != EventStatus::Active {
            return Err(Error::EventNotActive);
        }
        if max_price <= 0 {
            return Err(Error::InvalidMaxResalePrice);
        }
        if royalty_bps > 10_000 {
            return Err(Error::InvalidRoyaltyBps);
        }

        env.storage().persistent().set(
            &DataKey::ResaleRules(event_id),
            &ResaleRules {
                max_price,
                royalty_bps,
            },
        );
        bump_ttl(&env, &DataKey::ResaleRules(event_id));

        #[allow(deprecated)]
        env.events().publish(
            (Symbol::new(&env, "resale_rules_set"),),
            (event_id, max_price, royalty_bps),
        );
        Ok(())
    }

    /// Returns the resale rules configured for `event_id`, if any.
    pub fn get_resale_rules(env: Env, event_id: u32) -> Option<ResaleRules> {
        env.storage()
            .persistent()
            .get(&DataKey::ResaleRules(event_id))
    }

    /// Transfers ticket ownership from `from` to `to`, paid according to the
    /// event's resale rules.
    ///
    /// - If the event has no resale rules configured, this behaves exactly
    ///   like `transfer_ticket`: a free ownership reassignment, no USDC moves.
    /// - If resale rules are set, `price` must be either zero (a free gift,
    ///   same as `transfer_ticket` — resale rules cap what a *paid* resale
    ///   may charge, they don't block a free transfer) or positive and no
    ///   greater than the configured max price. For a positive price, USDC
    ///   is transferred from `to` to `from`, minus a royalty (`royalty_bps`
    ///   of `price`) which is routed directly to the organizer and recorded
    ///   on-chain via `get_royalties`.
    ///
    /// The `max_per_buyer` per-tier limit applies only to tickets purchased
    /// via `buy_tickets`; it does not restrict free gifts or paid resales.
    /// A resale to an address at its `max_per_buyer` cap succeeds deliberately,
    /// since the recipient never purchased the ticket from the contract.
    ///
    /// Rules enforced (shared with `transfer_ticket`):
    /// - `from` must be the current ticket owner and must authorize the call.
    /// - The event must not be `Cancelled` or `Ended`.
    /// - The ticket must not have been redeemed already.
    /// - `to` must differ from `from`.
    /// - When resale rules are set, `to` must also authorize the call, since
    ///   their USDC is what moves.
    ///
    /// Errors:
    /// - `ContractPaused`, `EventPaused` (the event itself was paused via
    ///   `pause_event`, independent of the contract-wide pause),
    /// - `EventNotFound`, `TicketNotFound`, `EventNotActive`,
    /// - `NotOwner`, `InvalidRecipient`, `AlreadyRedeemed`,
    /// - `ResalePriceExceedsCap` if resale rules are set and `price` is
    ///   negative, or positive and exceeds the configured max price.
    /// - `TooManyRoyalties` if the per-event royalty record cap is reached.
    pub fn resell_ticket(
        env: Env,
        from: Address,
        event_id: u32,
        ticket_id: u32,
        to: Address,
        price: i128,
    ) -> Result<(), Error> {
        require_not_paused(&env)?;
        require_event_not_paused(&env, event_id)?;
        from.require_auth();

        let event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;

        if event.status == EventStatus::Cancelled || event.status == EventStatus::Ended {
            return Err(Error::EventNotActive);
        }

        let mut ticket: Ticket = env
            .storage()
            .persistent()
            .get(&DataKey::Ticket(event_id, ticket_id))
            .ok_or(Error::TicketNotFound)?;

        if ticket.owner != from {
            return Err(Error::NotOwner);
        }
        if to == from {
            return Err(Error::InvalidRecipient);
        }
        if ticket.redeemed {
            return Err(Error::AlreadyRedeemed);
        }

        let rules: Option<ResaleRules> = env
            .storage()
            .persistent()
            .get(&DataKey::ResaleRules(event_id));

        if let Some(rules) = rules {
            // price == 0 is a free transfer (same as `transfer_ticket`).
            // Resale rules cap what a *paid* resale may charge, they don't
            // block a free gift just because the organizer has configured
            // a max price and royalty.
            if price < 0 || (price != 0 && price > rules.max_price) {
                return Err(Error::ResalePriceExceedsCap);
            }

            if price == 0 {
                transfer_ticket_ownership(&env, event_id, ticket_id, &mut ticket, &to)?;
                #[allow(deprecated)]
                env.events().publish(
                    (Symbol::new(&env, "ticket_transferred"),),
                    (event_id, ticket_id, from.clone(), to.clone()),
                );
                return Ok(());
            }

            // The buyer's USDC is moving, so the buyer must authorize this
            // call too, not just the seller (`from`).
            to.require_auth();

            let royalty = price
                .checked_mul(i128::from(rules.royalty_bps))
                .ok_or(Error::InvalidAmount)?
                / 10_000;
            let seller_amount = price - royalty;

            // Effects: update ownership before external calls.
            transfer_ticket_ownership(&env, event_id, ticket_id, &mut ticket, &to)?;

            // Record the royalty on-chain so it is queryable and visible in
            // get_event_summary, even though it never touches event.balance.
            if royalty > 0 {
                let mut royalties: Vec<Royalty> = env
                    .storage()
                    .persistent()
                    .get(&DataKey::Royalties(event_id))
                    .unwrap_or_else(|| Vec::new(&env));
                if royalties.len() >= MAX_ROYALTIES {
                    return Err(Error::TooManyRoyalties);
                }
                royalties.push_back(Royalty {
                    ticket_id,
                    amount: royalty,
                });
                env.storage()
                    .persistent()
                    .set(&DataKey::Royalties(event_id), &royalties);
                bump_ttl(&env, &DataKey::Royalties(event_id));
            }

            let token_addr: Address = env
                .storage()
                .instance()
                .get(&DataKey::Token)
                .ok_or(Error::NotInitialized)?;
            let token_client = TokenClient::new(&env, &token_addr);

            // Interactions: external token transfers after all state is settled.
            if seller_amount > 0 {
                token_client.transfer(&to, &from, &seller_amount);
            }
            if royalty > 0 {
                token_client.transfer(&to, &event.organizer, &royalty);
            }

            #[allow(deprecated)]
            env.events().publish(
                (Symbol::new(&env, "ticket_resold"),),
                (
                    event_id,
                    ticket_id,
                    from.clone(),
                    to.clone(),
                    price,
                    royalty,
                ),
            );
        } else {
            transfer_ticket_ownership(&env, event_id, ticket_id, &mut ticket, &to)?;
            #[allow(deprecated)]
            env.events().publish(
                (Symbol::new(&env, "ticket_transferred"),),
                (event_id, ticket_id, from.clone(), to.clone()),
            );
        }

        Ok(())
    }

    /// Sponsor contributes USDC to an event.
    /// Contribution is recorded publicly against the sponsor's address.
    pub fn sponsor_event(
        env: Env,
        sponsor: Address,
        event_id: u32,
        amount: i128,
    ) -> Result<(), Error> {
        require_not_paused(&env)?;
        require_event_not_paused(&env, event_id)?;
        sponsor.require_auth();

        if amount <= 0 {
            return Err(Error::InvalidAmount);
        }

        let mut event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;
        if event.status != EventStatus::Active {
            return Err(Error::EventNotActive);
        }

        let token_addr: Address = env
            .storage()
            .instance()
            .get(&DataKey::Token)
            .ok_or(Error::NotInitialized)?;

        let mut sponsorships: Vec<Sponsorship> = env
            .storage()
            .persistent()
            .get(&DataKey::Sponsorships(event_id))
            .unwrap_or_else(|| Vec::new(&env));
        if sponsorships.len() >= MAX_SPONSORSHIPS {
            return Err(Error::TooManySponsors);
        }
        sponsorships.push_back(Sponsorship {
            sponsor: sponsor.clone(),
            amount,
        });
        env.storage()
            .persistent()
            .set(&DataKey::Sponsorships(event_id), &sponsorships);
        bump_ttl(&env, &DataKey::Sponsorships(event_id));

        event.balance = event
            .balance
            .checked_add(amount)
            .ok_or(Error::InvalidAmount)?;
        env.storage()
            .persistent()
            .set(&DataKey::Event(event_id), &event);
        bump_ttl(&env, &DataKey::Event(event_id));

        TokenClient::new(&env, &token_addr).transfer(
            &sponsor,
            env.current_contract_address(),
            &amount,
        );

        #[allow(deprecated)]
        env.events().publish(
            (Symbol::new(&env, "event_sponsored"),),
            (event_id, sponsor.clone(), amount),
        );
        Ok(())
    }

    // ─── Payouts ──────────────────────────────────────────────────────────────

    /// Organizer disburses `amount` USDC from the event balance to `recipient`.
    /// Only callable on an Ended event; every disbursement is recorded on-chain.
    pub fn payout(
        env: Env,
        organizer: Address,
        event_id: u32,
        recipient: Address,
        amount: i128,
    ) -> Result<(), Error> {
        require_not_paused(&env)?;
        organizer.require_auth();

        payout_inner(&env, &organizer, event_id, &recipient, amount)
    }

    /// Organizer disburses USDC from an Ended event's balance to several
    /// recipients in one call: `amounts[i]` goes to `recipients[i]`.
    ///
    /// Each pair is validated and recorded exactly as a separate `payout`
    /// call would be, in order, and each counts toward the per-event
    /// `MAX_PAYOUTS` cap.
    ///
    /// All-or-nothing: if any pair fails (e.g. its amount exceeds the balance
    /// left after the earlier pairs, or it would exceed `MAX_PAYOUTS`), the
    /// whole call fails and transaction atomicity rolls back every earlier
    /// payout in the batch. An empty batch returns zero.
    ///
    /// Returns the total amount disbursed, in USDC stroops.
    ///
    /// Errors:
    /// - `BatchLengthMismatch` if `recipients` and `amounts` differ in length,
    /// - any error `payout` returns, for the first pair that fails.
    pub fn batch_payout(
        env: Env,
        organizer: Address,
        event_id: u32,
        recipients: Vec<Address>,
        amounts: Vec<i128>,
    ) -> Result<i128, Error> {
        require_not_paused(&env)?;
        organizer.require_auth();

        if recipients.len() != amounts.len() {
            return Err(Error::BatchLengthMismatch);
        }

        let mut total_paid = 0_i128;
        for i in 0..recipients.len() {
            let recipient = recipients.get(i).unwrap();
            let amount = amounts.get(i).unwrap();
            payout_inner(&env, &organizer, event_id, &recipient, amount)?;
            total_paid = total_paid.checked_add(amount).ok_or(Error::InvalidAmount)?;
        }
        Ok(total_paid)
    }

    /// Sponsor claims their basis-point share of ticket revenue after the
    /// event has ended. Organizer payouts made before this call reduce the
    /// event balance from which the claim can be paid.
    ///
    /// The claim is recorded in the event's payout ledger and may be made only
    /// once per sponsor.
    pub fn claim_sponsor_revenue(env: Env, sponsor: Address, event_id: u32) -> Result<i128, Error> {
        require_not_paused(&env)?;
        sponsor.require_auth();

        let mut event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;
        if event.status != EventStatus::Ended {
            return Err(Error::EventNotEnded);
        }

        let claimed_key = DataKey::SponsorRevenueClaimed(event_id, sponsor.clone());
        if env.storage().persistent().has(&claimed_key) {
            return Err(Error::RevenueAlreadyClaimed);
        }

        let share = Self::get_sponsor_share(env.clone(), event_id, sponsor.clone())?;
        if share == 0 {
            return Err(Error::NoRevenueDue);
        }

        let summary = Self::get_event_summary(env.clone(), event_id)?;
        let amount = summary
            .ticket_revenue
            .checked_mul(share)
            .ok_or(Error::InvalidAmount)?
            / 10_000;
        if amount == 0 {
            return Err(Error::NoRevenueDue);
        }
        if amount > event.balance {
            return Err(Error::InsufficientBalance);
        }

        let mut revenues: Vec<i128> = env
            .storage()
            .persistent()
            .get(&DataKey::SponsorRevenues(event_id))
            .unwrap_or_else(|| Vec::new(&env));
        // No MAX_PAYOUTS cap on sponsor revenues — they are a separate ledger
        // from organizer payouts. A sponsor can only claim once (checked above).

        event.balance = event
            .balance
            .checked_sub(amount)
            .ok_or(Error::InsufficientBalance)?;
        env.storage()
            .persistent()
            .set(&DataKey::Event(event_id), &event);
        env.storage().persistent().set(&claimed_key, &true);
        bump_ttl(&env, &claimed_key);
        bump_ttl(&env, &DataKey::SponsorRevenues(event_id));

        revenues.push_back(amount);
        env.storage().persistent().set(&DataKey::SponsorRevenues(event_id), &revenues);

        let token_addr: Address = env
            .storage()
            .instance()
            .get(&DataKey::Token)
            .ok_or(Error::NotInitialized)?;
        TokenClient::new(&env, &token_addr).transfer(
            &env.current_contract_address(),
            &sponsor,
            &amount,
        );
        #[allow(deprecated)]
        env.events().publish(
            (Symbol::new(&env, "sponsor_revenue_claimed"),),
            (event_id, sponsor, amount),
        );

        Ok(amount)
    }

    /// Withdraws the sponsor revenue residual from the event after all sponsor
    /// claims have been settled.
    ///
    /// The residual is defined as `ticket_revenue - sponsor_revenue_total`,
    /// where `sponsor_revenue_total` is the sum of all amounts paid out via
    /// `claim_sponsor_revenue`. Due to truncating integer division in
    /// `get_sponsor_share` and `claim_sponsor_revenue`, this residual is often
    /// a small amount of stroops (dust) that would otherwise remain stuck in
    /// the contract.
    ///
    /// Only the event organizer may call this function. The function reverts
    /// if the event is not ended, if the residual is zero, or if the residual
    /// has already been withdrawn.
    ///
    /// Errors:
    /// - `EventNotEnded` if the event is not in `Ended` status.
    /// - `NoRevenueDue` if the residual is zero (no dust to withdraw).
    /// - `SponsorResidualWithdrawn` if the residual has already been
    ///   withdrawn by a previous call.
    pub fn withdraw_sponsor_residual(env: Env, organizer: Address, event_id: u32) -> Result<i128, Error> {
        require_not_paused(&env)?;
        organizer.require_auth();

        let event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;
        if event.status != EventStatus::Ended {
            return Err(Error::EventNotEnded);
        }

        let summary = Self::get_event_summary(env.clone(), event_id)?;
        let residual = summary.ticket_revenue - summary.sponsor_revenue_total;
        if residual == 0 {
            return Err(Error::NoRevenueDue);
        }

        // Check if already withdrawn.
        let withdrawn_key = DataKey::SponsorResidualWithdrawn;
        if env.storage().persistent().has(&withdrawn_key) {
            return Err(Error::SponsorResidualWithdrawn);
        }

        let token_addr: Address = env
            .storage()
            .instance()
            .get(&DataKey::Token)
            .ok_or(Error::NotInitialized)?;
        TokenClient::new(&env, &token_addr).transfer(
            &env.current_contract_address(),
            &organizer,
            &residual,
        );
        #[allow(deprecated)]
        env.events().publish(
            (Symbol::new(&env, "sponsor_residual_withdrawn"),),
            (event_id, organizer, residual),
        );
        // Mark the residual as withdrawn so it cannot be claimed again.
        env.storage().persistent().set(&withdrawn_key, &true);
        bump_ttl(&env, &withdrawn_key);

        Ok(residual)
    }

    /// Renews `event_id`'s persistent-storage TTL (see `TTL_EXTEND_TO`), so
    /// an event that's gone quiet — no new tickets, resales, or
    /// sponsorships to otherwise bump its entries — doesn't silently become
    /// unreadable once its TTL lapses.
    ///
    /// Who may call:
    /// - Anyone, no authorization required: this can only extend an entry's
    ///   life, never shorten it or expose anything not already public via
    ///   `get_event`/`get_tiers`/`get_sponsorships`.
    ///
    /// Errors:
    /// - `EventNotFound` if no event exists with the supplied id.
    pub fn bump_event_ttl(env: Env, event_id: u32) -> Result<(), Error> {
        if !env.storage().persistent().has(&DataKey::Event(event_id)) {
            return Err(Error::EventNotFound);
        }
        bump_ttl(&env, &DataKey::Event(event_id));
        bump_ttl(&env, &DataKey::Tiers(event_id));
        bump_ttl(&env, &DataKey::TicketCounter(event_id));
        bump_ttl(&env, &DataKey::Sponsorships(event_id));
        if env.storage().persistent().has(&DataKey::Payouts(event_id)) {
            bump_ttl(&env, &DataKey::Payouts(event_id));
        }
        if env
            .storage()
            .persistent()
            .has(&DataKey::ResaleRules(event_id))
        {
            bump_ttl(&env, &DataKey::ResaleRules(event_id));
        }
        if env
            .storage()
            .persistent()
            .has(&DataKey::Royalties(event_id))
        {
            bump_ttl(&env, &DataKey::Royalties(event_id));
        }
        Ok(())
    }

    /// Returns the Event record for `event_id`.
    ///
    /// Who may call:
    /// - Publicly readable by any caller (no authorization required).
    ///
    /// Errors:
    /// - `EventNotFound` if no event exists with the supplied id.
    pub fn get_event(env: Env, event_id: u32) -> Result<Event, Error> {
        env.storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)
    }

    /// Returns the stored ticket tiers for `event_id`.
    ///
    /// Who may call:
    /// - Publicly readable by any caller.
    ///
    /// Errors:
    /// - `TiersNotFound` if the event has no tiers stored.
    pub fn get_tiers(env: Env, event_id: u32) -> Result<Vec<TicketTier>, Error> {
        env.storage()
            .persistent()
            .get(&DataKey::Tiers(event_id))
            .ok_or(Error::TiersNotFound)
    }

    /// Returns a single ticket's ownership record.
    ///
    /// Who may call:
    /// - Publicly readable by any caller.
    ///
    /// Errors:
    /// - `TicketNotFound` if no ticket exists with the supplied id.
    /// Returns how many more tickets `tier_index` can sell for `event_id`
    /// (`supply_cap - tickets_sold`), so a caller can check before attempting
    /// `buy_tickets` rather than discovering `TierSoldOut` from a failed tx.
    ///
    /// Errors:
    /// - `TiersNotFound` if `event_id` does not correspond to a known event.
    /// - `InvalidTier` if `tier_index` is out of range for the event's tiers.
    pub fn get_tier_availability(env: Env, event_id: u32, tier_index: u32) -> Result<u32, Error> {
        let tiers: Vec<TicketTier> = env
            .storage()
            .persistent()
            .get(&DataKey::Tiers(event_id))
            .ok_or(Error::TiersNotFound)?;
        if tier_index >= tiers.len() {
            return Err(Error::InvalidTier);
        }
        let tier: TicketTier = tiers.get(tier_index).unwrap();
        Ok(tier.supply_cap - tier.tickets_sold)
    }

    pub fn get_ticket(env: Env, event_id: u32, ticket_id: u32) -> Result<Ticket, Error> {
        env.storage()
            .persistent()
            .get(&DataKey::Ticket(event_id, ticket_id))
            .ok_or(Error::TicketNotFound)
    }

    /// Returns every sponsorship contribution recorded for `event_id`.
    ///
    /// Who may call:
    /// - Publicly readable by any caller.
    ///
    /// Errors:
    /// - Never errors; returns an empty `Vec` if the event has no sponsorships.
    pub fn get_sponsorships(env: Env, event_id: u32) -> Vec<Sponsorship> {
        env.storage()
            .persistent()
            .get(&DataKey::Sponsorships(event_id))
            .unwrap_or_else(|| Vec::new(&env))
    }

    /// Returns every payout disbursed for `event_id`.
    ///
    /// Who may call:
    /// - Publicly readable by any caller.
    ///
    /// Errors:
    /// - Never errors; returns an empty `Vec` if the event has no payouts.
    pub fn get_payouts(env: Env, event_id: u32) -> Vec<Payout> {
        env.storage()
            .persistent()
            .get(&DataKey::Payouts(event_id))
            .unwrap_or_else(|| Vec::new(&env))
    }

    /// Returns every resale royalty recorded for `event_id`.
    ///
    /// Each entry corresponds to a single `resell_ticket` call that routed a
    /// nonzero royalty to the organizer.  Because royalties are paid
    /// peer-to-peer (buyer → organizer) and never touch the event balance,
    /// this list is the only on-chain record of that income stream.
    ///
    /// Who may call:
    /// - Publicly readable by any caller.
    ///
    /// Errors:
    /// - Never errors; returns an empty `Vec` if the event has no recorded royalties.
    pub fn get_royalties(env: Env, event_id: u32) -> Vec<Royalty> {
        env.storage()
            .persistent()
            .get(&DataKey::Royalties(event_id))
            .unwrap_or_else(|| Vec::new(&env))
    }

    /// Returns the total number of events ever created.
    ///
    /// Who may call:
    /// - Publicly readable by any caller.
    ///
    /// Errors:
    /// - Never errors; returns 0 before the first event is created.
    pub fn event_count(env: Env) -> u32 {
        env.storage()
            .instance()
            .get(&DataKey::EventCounter)
            .unwrap_or(0)
    }

    /// Returns the list of event IDs ever created by `organizer`.
    ///
    /// Who may call:
    /// - Publicly readable by any caller.
    ///
    /// Errors:
    /// - Never errors; returns an empty `Vec` for an address that has not
    ///   organized anything.
    pub fn get_events_by_organizer(env: Env, organizer: Address) -> Vec<u32> {
        env.storage()
            .persistent()
            .get(&DataKey::OrganizerEvents(organizer))
            .unwrap_or_else(|| Vec::new(&env))
    }

    /// Returns the subset of `organizer`'s events currently in `status`.
    ///
    /// Scans only that organizer's own event IDs (via `get_events_by_organizer`),
    /// not every event ever created, so cost stays proportional to how many
    /// events this one organizer has run rather than the whole contract.
    ///
    /// Who may call:
    /// - Publicly readable by any caller.
    ///
    /// Errors:
    /// - Never errors; returns an empty `Vec` if none of the organizer's
    ///   events are in `status`.
    pub fn get_organizer_events_by_status(
        env: Env,
        organizer: Address,
        status: EventStatus,
    ) -> Vec<u32> {
        let event_ids: Vec<u32> = env
            .storage()
            .persistent()
            .get(&DataKey::OrganizerEvents(organizer))
            .unwrap_or_else(|| Vec::new(&env));

        let mut matching = Vec::new(&env);
        for event_id in event_ids.iter() {
            if let Some(event) = env
                .storage()
                .persistent()
                .get::<DataKey, Event>(&DataKey::Event(event_id))
            {
                if event.status == status {
                    matching.push_back(event_id);
                }
            }
        }
        matching
    }

    /// Paginated form of `get_events_by_organizer`: returns up to `limit`
    /// (capped at `MAX_PAGE_LIMIT`) event IDs starting at `offset`.
    ///
    /// Who may call:
    /// - Publicly readable by any caller.
    ///
    /// Errors:
    /// - Never errors; an `offset` past the end of the list returns an
    ///   empty `Vec`.
    pub fn get_events_by_org_paged(
        env: Env,
        organizer: Address,
        offset: u32,
        limit: u32,
    ) -> Vec<u32> {
        let event_ids: Vec<u32> = env
            .storage()
            .persistent()
            .get(&DataKey::OrganizerEvents(organizer))
            .unwrap_or_else(|| Vec::new(&env));
        paginate(&env, &event_ids, offset, limit)
    }

    /// Paginated form of `get_organizer_events_by_status`: returns up to
    /// `limit` (capped at `MAX_PAGE_LIMIT`) matching event IDs starting at
    /// `offset`.
    ///
    /// Who may call:
    /// - Publicly readable by any caller.
    ///
    /// Errors:
    /// - Never errors; an `offset` past the end of the matching list returns
    ///   an empty `Vec`.
    pub fn get_org_events_by_status_paged(
        env: Env,
        organizer: Address,
        status: EventStatus,
        offset: u32,
        limit: u32,
    ) -> Vec<u32> {
        let matching = Self::get_organizer_events_by_status(env.clone(), organizer, status);
        paginate(&env, &matching, offset, limit)
    }

    /// Returns the number of tickets sold for `event_id`.
    ///
    /// Who may call:
    /// - Publicly readable by any caller.
    ///
    /// Errors:
    /// - Never errors; returns 0 if no tickets have been sold.
    pub fn ticket_count(env: Env, event_id: u32) -> u32 {
        env.storage()
            .persistent()
            .get(&DataKey::TicketCounter(event_id))
            .unwrap_or(0)
    }

    /// Returns the token contract address configured during initialize.
    pub fn get_token(env: Env) -> Result<Address, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Token)
            .ok_or(Error::NotInitialized)
    }

    /// Rotates the admin key.
    ///
    /// What it does:
    /// - Replaces the stored admin address with `new_admin`.
    ///
    /// Who may call:
    /// - Only the current admin (`current_admin` must authorize the call and
    ///   match the recorded admin).
    ///
    /// Errors:
    /// - `NotInitialized` if the contract hasn't been initialized.
    /// - `Unauthorized` if `current_admin` doesn't match the recorded admin.
    pub fn set_admin(env: Env, current_admin: Address, new_admin: Address) -> Result<(), Error> {
        current_admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::NotInitialized)?;
        if current_admin != stored_admin {
            return Err(Error::Unauthorized);
        }
        env.storage().instance().set(&DataKey::Admin, &new_admin);
        env.storage().instance().remove(&DataKey::ProposedAdmin);
        #[allow(deprecated)]
        env.events().publish(
            (Symbol::new(&env, "admin_changed"),),
            (stored_admin, new_admin),
        );
        Ok(())
    }

    /// Proposes a new admin. The proposed address must later call `accept_admin`.
    pub fn propose_admin(env: Env, current_admin: Address, proposed: Address) -> Result<(), Error> {
        current_admin.require_auth();
        let stored_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::NotInitialized)?;
        if current_admin != stored_admin {
            return Err(Error::Unauthorized);
        }
        env.storage()
            .instance()
            .set(&DataKey::ProposedAdmin, &proposed);
        Ok(())
    }

    /// Accepts a pending admin proposal and rotates admin to the caller.
    pub fn accept_admin(env: Env, proposed: Address) -> Result<(), Error> {
        proposed.require_auth();
        let pending: Address = env
            .storage()
            .instance()
            .get(&DataKey::ProposedAdmin)
            .ok_or(Error::NoPendingAdminProposal)?;
        if proposed != pending {
            return Err(Error::Unauthorized);
        }
        let old_admin: Address = env
            .storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::NotInitialized)?;
        env.storage().instance().set(&DataKey::Admin, &proposed);
        env.storage().instance().remove(&DataKey::ProposedAdmin);
        #[allow(deprecated)]
        env.events()
            .publish((Symbol::new(&env, "admin_changed"),), (old_admin, proposed));
        Ok(())
    }

    /// Returns the admin address configured during initialize.
    pub fn get_admin(env: Env) -> Result<Address, Error> {
        env.storage()
            .instance()
            .get(&DataKey::Admin)
            .ok_or(Error::NotInitialized)
    }

    /// Returns the current USDC balance held by the contract for an event.
    /// Convenience wrapper around get_event so callers don't decode the full struct.
    pub fn get_balance(env: Env, event_id: u32) -> Result<i128, Error> {
        let event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;
        Ok(event.balance)
    }

    /// Returns a single audit view of an event's money: what came in from
    /// tickets, what came in from sponsors, what went out, and what is left.
    /// Also includes the total resale royalties paid directly to the organizer.
    ///
    /// Every figure is derived from the same records the itemized queries read,
    /// so the summary cannot drift from `get_sponsorships` / `get_payouts` /
    /// `get_royalties`. The scans are bounded by MAX_TIERS, MAX_SPONSORSHIPS,
    /// MAX_PAYOUTS, and MAX_ROYALTIES.
    ///
    /// The contract guarantees
    /// `total_collected == total_paid_out + refunded_total + balance`.
    /// `royalty_total` is tracked separately because royalties flow
    /// peer-to-peer and never touch the event balance.
    pub fn get_event_summary(env: Env, event_id: u32) -> Result<EventSummary, Error> {
        let event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;

        let tiers: Vec<TicketTier> = env
            .storage()
            .persistent()
            .get(&DataKey::Tiers(event_id))
            .ok_or(Error::TiersNotFound)?;

        let mut ticket_revenue: i128 = 0;
        for t in tiers.iter() {
            let line = t
                .price
                .checked_mul(i128::from(t.tickets_sold))
                .ok_or(Error::InvalidAmount)?;
            ticket_revenue = ticket_revenue
                .checked_add(line)
                .ok_or(Error::InvalidAmount)?;
        }

        let sponsorships: Vec<Sponsorship> = env
            .storage()
            .persistent()
            .get(&DataKey::Sponsorships(event_id))
            .unwrap_or_else(|| Vec::new(&env));

        let mut sponsorship_total: i128 = 0;
        for s in sponsorships.iter() {
            sponsorship_total = sponsorship_total
                .checked_add(s.amount)
                .ok_or(Error::InvalidAmount)?;
        }

        let payouts: Vec<Payout> = env
            .storage()
            .persistent()
            .get(&DataKey::Payouts(event_id))
            .unwrap_or_else(|| Vec::new(&env));

        let mut total_paid_out: i128 = 0;
        for p in payouts.iter() {
            total_paid_out = total_paid_out
                .checked_add(p.amount)
                .ok_or(Error::InvalidAmount)?;
        }

        let royalties: Vec<Royalty> = env
            .storage()
            .persistent()
            .get(&DataKey::Royalties(event_id))
            .unwrap_or_else(|| Vec::new(&env));

        let mut royalty_total: i128 = 0;
        for r in royalties.iter() {
            royalty_total = royalty_total
                .checked_add(r.amount)
                .ok_or(Error::InvalidAmount)?;
        }

        let sponsor_revenues: Vec<i128> = env
            .storage()
            .persistent()
            .get(&DataKey::SponsorRevenues(event_id))
            .unwrap_or_else(|| Vec::new(&env));

        let mut sponsor_revenue_total: i128 = 0;
        for i in 0..sponsor_revenues.len() {
            sponsor_revenue_total += sponsor_revenues.get(i).unwrap();
        }

        let refunded_total: i128 = env
            .storage()
            .persistent()
            .get(&DataKey::RefundedTotal(event_id))
            .unwrap_or(0);

        Ok(EventSummary {
            ticket_revenue,
            sponsorship_total,
            total_collected: ticket_revenue
                .checked_add(sponsorship_total)
                .ok_or(Error::InvalidAmount)?,
            total_paid_out,
            balance: event.balance,
            refunded_total,
            royalty_total,
            sponsor_revenue_total,
        })
    }

    /// Returns the sponsor's share of total sponsorship for an event in basis points
    /// (1 bp = 0.01%, 10_000 bp = 100%).
    /// Returns 0 if the address has not sponsored the event or if total sponsorship is zero.
    ///
    /// Errors:
    /// - `EventNotFound` if `event_id` does not correspond to a known event.
    pub fn get_sponsor_share(env: Env, event_id: u32, sponsor: Address) -> Result<i128, Error> {
        env.storage()
            .persistent()
            .get::<_, Event>(&DataKey::Event(event_id))
            .ok_or(Error::EventNotFound)?;

        let sponsorships: Vec<Sponsorship> = env
            .storage()
            .persistent()
            .get(&DataKey::Sponsorships(event_id))
            .unwrap_or_else(|| Vec::new(&env));

        let mut sponsor_total: i128 = 0;
        let mut grand_total: i128 = 0;

        for i in 0..sponsorships.len() {
            let s: Sponsorship = sponsorships.get(i).unwrap();
            grand_total += s.amount;
            if s.sponsor == sponsor {
                sponsor_total += s.amount;
            }
        }

        if grand_total == 0 {
            return Ok(0);
        }

        // Return share in basis points (sponsor_total / grand_total * 10_000)
        Ok(sponsor_total * 10_000 / grand_total)
    }
}

#[cfg(test)]
mod test;
