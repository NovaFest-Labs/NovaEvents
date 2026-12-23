/**
 * NovaEvents TypeScript SDK
 *
 * Auto-generated bindings for the NovaEvents Soroban contract.
 * Contract ID: CABTSQOXHOOAFFWBPDIXAPAL7KKV76WFL3WLGBUH6SLJ7R2BO5YNWKFU
 * Network: testnet
 *
 * Generated via:
 *   stellar contract bindings typescript \
 *     --contract-id CABTSQOXHOOAFFWBPDIXAPAL7KKV76WFL3WLGBUH6SLJ7R2BO5YNWKFU \
 *     --network testnet \
 *     --output-dir ./sdk
 */

import {
  Account,
  Address,
  Contract,
  Keypair,
  nativeToScVal,
  Networks,
  rpc,
  scValToNative,
  TransactionBuilder,
  xdr,
} from "@stellar/stellar-sdk";

// ─── Constants ────────────────────────────────────────────────────────────────

export const CONTRACT_ID =
  "CABTSQOXHOOAFFWBPDIXAPAL7KKV76WFL3WLGBUH6SLJ7R2BO5YNWKFU";

export const TESTNET_RPC_URL = "https://soroban-testnet.stellar.org";
export const TESTNET_NETWORK_PASSPHRASE = Networks.TESTNET;

// ─── Types ────────────────────────────────────────────────────────────────────

/** Input shape for a ticket tier when creating an event. */
export interface TierInput {
  name: string;
  /** Price in USDC stroops (1 USDC = 10_000_000). */
  price: bigint;
  supply_cap: number;
  /** Optional cap on how many tickets one buyer may own in this tier. */
  max_per_buyer?: number | null;
}

/** Stored state for a ticket tier, extended with live sales count. */
export interface TicketTier {
  name: string;
  price: bigint;
  supply_cap: number;
  tickets_sold: number;
  /** Optional cap on how many tickets one buyer may own in this tier. */
  max_per_buyer: number | null;
}

export type EventStatus = "Active" | "Ended" | "Cancelled";

export interface NovaEvent {
  organizer: string;
  name: string;
  description: string;
  venue: string;
  /** Unix timestamp of the event date. */
  date_unix: bigint;
  /** Funding goal in USDC stroops. */
  funding_goal: bigint;
  /** Current USDC balance held by the contract for this event. */
  balance: bigint;
  status: EventStatus;
}

/** On-chain proof of ticket ownership. */
export interface Ticket {
  event_id: number;
  tier_index: number;
  owner: string;
  redeemed: boolean;
}

/** A public sponsorship contribution record. */
export interface Sponsorship {
  sponsor: string;
  amount: bigint;
}

/** A record of a single payout disbursed from an event's balance. */
export interface Payout {
  recipient: string;
  amount: bigint;
}

/**
 * A record of a single resale royalty paid directly to the organizer.
 * Recorded each time `resell_ticket` routes a nonzero royalty.
 */
export interface Royalty {
  ticket_id: number;
  amount: bigint;
}

/**
 * Per-event resale rules for paid ticket transfers.
 * `royalty_bps` is in basis points (1 bp = 0.01%, 10_000 bp = 100%).
 */
export interface ResaleRules {
  max_price: bigint;
  royalty_bps: number;
}

/**
 * Aggregated financial view of an event, so an auditor can confirm in one call
 * that every unit collected is still held or accounted for as a disbursement.
 *
 * The contract guarantees
 * `total_collected == total_paid_out + refunded_total + balance`.
 * Resale royalties flow peer-to-peer (buyer → organizer) and never touch the
 * event balance, so they are tracked separately in `royalty_total`.
 */
export interface EventSummary {
  /** Sum of every ticket sold, priced at its tier. */
  ticket_revenue: bigint;
  /** Sum of every sponsorship contribution. */
  sponsorship_total: bigint;
  /** `ticket_revenue + sponsorship_total`. */
  total_collected: bigint;
  /** Sum of every payout disbursed from the event balance. */
  total_paid_out: bigint;
  /** Funds still held by the contract for this event. */
  balance: bigint;
  /** Sum of every refund claimed via claim_ticket_refund / claim_sponsorship_refund. */
  refunded_total: bigint;
  /** Sum of every resale royalty paid directly to the organizer. */
  royalty_total: bigint;
}

/** The contract's hardcoded public input bounds, as returned by `get_limits`. */
export interface ContractLimits {
  max_tiers: number;
  max_sponsorships: number;
  max_payouts: number;
  max_royalties: number;
  max_events_per_organizer: number;
  /** Maximum event name length, in bytes. */
  max_name_len: number;
  /** Maximum event description length, in bytes. */
  max_description_len: number;
  /** Maximum event venue length, in bytes. */
  max_venue_len: number;
}

// ─── XDR helpers ─────────────────────────────────────────────────────────────

function addressToScVal(address: string): xdr.ScVal {
  return nativeToScVal(Address.fromString(address), { type: "address" });
}

// Soroban encodes Option<T> as a Vec with zero or one element.
function optionalU32ToScVal(value: number | null | undefined): xdr.ScVal {
  if (value === null || value === undefined) {
    return xdr.ScVal.scvVec([]);
  }
  return xdr.ScVal.scvVec([nativeToScVal(value, { type: "u32" })]);
}

function scValToOptionalU32(
  native: Record<string, unknown>,
  key: string
): number | null {
  const raw = native[key];
  if (raw === null || raw === undefined) {
    return null;
  }
  const vec = raw as unknown[];
  if (!Array.isArray(vec) || vec.length === 0) {
    return null;
  }
  return vec[0] as number;
}

function tierInputToScVal(tier: TierInput): xdr.ScVal {
  return xdr.ScVal.scvMap([
    new xdr.ScMapEntry({
      key: xdr.ScVal.scvSymbol("name"),
      val: nativeToScVal(tier.name, { type: "string" }),
    }),
    new xdr.ScMapEntry({
      key: xdr.ScVal.scvSymbol("price"),
      val: nativeToScVal(tier.price, { type: "i128" }),
    }),
    new xdr.ScMapEntry({
      key: xdr.ScVal.scvSymbol("supply_cap"),
      val: nativeToScVal(tier.supply_cap, { type: "u32" }),
    }),
    new xdr.ScMapEntry({
      key: xdr.ScVal.scvSymbol("max_per_buyer"),
      val: optionalU32ToScVal(tier.max_per_buyer),
    }),
  ]);
}

function tierInputsToScVal(tiers: TierInput[]): xdr.ScVal {
  return xdr.ScVal.scvVec(tiers.map(tierInputToScVal));
}

function eventStatusToScVal(status: EventStatus): xdr.ScVal {
  return xdr.ScVal.scvVec([xdr.ScVal.scvSymbol(status)]);
}

function scValToEvent(val: xdr.ScVal): NovaEvent {
  const native = scValToNative(val) as Record<string, unknown>;
  return {
    organizer: (native["organizer"] as Address).toString(),
    name: native["name"] as string,
    description: native["description"] as string,
    venue: native["venue"] as string,
    date_unix: native["date_unix"] as bigint,
    funding_goal: native["funding_goal"] as bigint,
    balance: native["balance"] as bigint,
    status: native["status"] as EventStatus,
  };
}

function scValToTicketTier(val: xdr.ScVal): TicketTier {
  const native = scValToNative(val) as Record<string, unknown>;
  return {
    name: native["name"] as string,
    price: native["price"] as bigint,
    supply_cap: native["supply_cap"] as number,
    tickets_sold: native["tickets_sold"] as number,
    max_per_buyer: scValToOptionalU32(native, "max_per_buyer"),
  };
}

function scValToTicket(val: xdr.ScVal): Ticket {
  const native = scValToNative(val) as Record<string, unknown>;
  return {
    event_id: native["event_id"] as number,
    tier_index: native["tier_index"] as number,
    owner: (native["owner"] as Address).toString(),
    redeemed: native["redeemed"] as boolean,
  };
}

function scValToSponsorship(val: xdr.ScVal): Sponsorship {
  const native = scValToNative(val) as Record<string, unknown>;
  return {
    sponsor: (native["sponsor"] as Address).toString(),
    amount: native["amount"] as bigint,
  };
}

function scValToPayout(val: xdr.ScVal): Payout {
  const native = scValToNative(val) as Record<string, unknown>;
  return {
    recipient: (native["recipient"] as Address).toString(),
    amount: native["amount"] as bigint,
  };
}

function scValToRoyalty(val: xdr.ScVal): Royalty {
  const native = scValToNative(val) as Record<string, unknown>;
  return {
    ticket_id: native["ticket_id"] as number,
    amount: native["amount"] as bigint,
  };
}

function scValToResaleRules(val: xdr.ScVal): ResaleRules {
  const native = scValToNative(val) as Record<string, unknown>;
  return {
    max_price: native["max_price"] as bigint,
    royalty_bps: native["royalty_bps"] as number,
  };
}

function scValToEventSummary(val: xdr.ScVal): EventSummary {
  const native = scValToNative(val) as Record<string, unknown>;
  return {
    ticket_revenue: native["ticket_revenue"] as bigint,
    sponsorship_total: native["sponsorship_total"] as bigint,
    total_collected: native["total_collected"] as bigint,
    total_paid_out: native["total_paid_out"] as bigint,
    balance: native["balance"] as bigint,
    refunded_total: native["refunded_total"] as bigint,
    royalty_total: native["royalty_total"] as bigint,
  };
}

function scValToContractLimits(val: xdr.ScVal): ContractLimits {
  const native = scValToNative(val) as Record<string, unknown>;
  return {
    max_tiers: native["max_tiers"] as number,
    max_sponsorships: native["max_sponsorships"] as number,
    max_payouts: native["max_payouts"] as number,
    max_royalties: native["max_royalties"] as number,
    max_events_per_organizer: native["max_events_per_organizer"] as number,
    max_name_len: native["max_name_len"] as number,
    max_description_len: native["max_description_len"] as number,
    max_venue_len: native["max_venue_len"] as number,
  };
}

// ─── Client options ───────────────────────────────────────────────────────────

export interface NovaEventsClientOptions {
  /** Soroban RPC URL. Defaults to testnet. */
  rpcUrl?: string;
  /** Network passphrase. Defaults to testnet. */
  networkPassphrase?: string;
  /** Contract ID. Defaults to the deployed testnet contract. */
  contractId?: string;
}

export interface SignerOptions {
  /** Keypair used to sign the transaction. Required for write operations. */
  signer: Keypair;
  /** Fee in stroops. Defaults to 100. */
  fee?: string;
}

// ─── NovaEventsClient ────────────────────────────────────────────────────────

/**
 * Typed client for the NovaEvents Soroban contract.
 *
 * @example
 * ```ts
 * import { NovaEventsClient } from "novaevents-sdk";
 *
 * const client = new NovaEventsClient();
 * const event = await client.get_event(0);
 * console.log(event.name);
 * ```
 */
export class NovaEventsClient {
  private readonly server: rpc.Server;
  private readonly contractId: string;
  private readonly networkPassphrase: string;
  private readonly contract: Contract;

  constructor(opts: NovaEventsClientOptions = {}) {
    this.contractId = opts.contractId ?? CONTRACT_ID;
    this.networkPassphrase =
      opts.networkPassphrase ?? TESTNET_NETWORK_PASSPHRASE;
    this.server = new rpc.Server(opts.rpcUrl ?? TESTNET_RPC_URL, {
      allowHttp: false,
    });
    this.contract = new Contract(this.contractId);
  }

  // ─── Helpers ───────────────────────────────────────────────────────────────

  /** Build, simulate, sign, and submit a transaction. */
  private async invoke(
    operation: xdr.Operation,
    opts: SignerOptions
  ): Promise<xdr.ScVal> {
    const source = await this.server.getAccount(
      opts.signer.publicKey()
    );
    const fee = opts.fee ?? "100";
    const tx = new TransactionBuilder(source, {
      fee,
      networkPassphrase: this.networkPassphrase,
    })
      .addOperation(operation)
      .setTimeout(30)
      .build();

    const simResult = await this.server.simulateTransaction(tx);
    if (rpc.Api.isSimulationError(simResult)) {
      throw new Error(`Simulation failed: ${simResult.error}`);
    }

    const prepared = rpc.assembleTransaction(tx, simResult).build();
    prepared.sign(opts.signer);

    const sendResult = await this.server.sendTransaction(prepared);
    if (sendResult.status === "ERROR") {
      throw new Error(
        `Transaction failed: ${JSON.stringify(sendResult.errorResult)}`
      );
    }

    // Poll until confirmed. Bounded to roughly the transaction's own
    // validity window (setTimeout(30) above) so a stuck RPC node or a
    // transaction that never gets included can't hang the caller forever.
    const maxAttempts = 30;
    let attempts = 0;
    let getResult = await this.server.getTransaction(sendResult.hash);
    while (
      getResult.status === rpc.Api.GetTransactionStatus.NOT_FOUND &&
      attempts < maxAttempts
    ) {
      await new Promise((r) => setTimeout(r, 1000));
      getResult = await this.server.getTransaction(sendResult.hash);
      attempts++;
    }

    if (getResult.status === rpc.Api.GetTransactionStatus.NOT_FOUND) {
      throw new Error(
        `Transaction ${sendResult.hash} was not confirmed after ${maxAttempts} seconds`
      );
    }

    if (getResult.status === rpc.Api.GetTransactionStatus.FAILED) {
      throw new Error("Transaction failed on-chain");
    }

    return (getResult as rpc.Api.GetSuccessfulTransactionResponse)
      .returnValue ?? xdr.ScVal.scvVoid();
  }

  /** Simulate a read-only call and return the raw ScVal result. */
  private async query(operation: xdr.Operation): Promise<xdr.ScVal> {
    // For read-only calls, simulation doesn't require a funded account —
    // a fresh keypair with sequence "0" is enough to build a valid transaction.
    const dummySource = new Account(Keypair.random().publicKey(), "0");
    const simResult = await this.server.simulateTransaction(
      new TransactionBuilder(dummySource, {
        fee: "100",
        networkPassphrase: this.networkPassphrase,
      })
        .addOperation(operation)
        .setTimeout(30)
        .build()
    );

    if (rpc.Api.isSimulationError(simResult)) {
      throw new Error(`Query failed: ${simResult.error}`);
    }

    const success = simResult as rpc.Api.SimulateTransactionSuccessResponse;
    return success.result?.retval ?? xdr.ScVal.scvVoid();
  }

  // ─── Write functions ───────────────────────────────────────────────────────

  /**
   * One-time setup: authorize an admin and record the USDC token contract address.
   */
  async initialize(
    admin: string,
    token: string,
    opts: SignerOptions
  ): Promise<void> {
    const op = this.contract.call(
      "initialize",
      addressToScVal(admin),
      addressToScVal(token)
    );
    await this.invoke(op, opts);
  }

  /**
   * Organizer creates a new event with one or more ticket tiers.
   * @returns The new event ID.
   */
  async create_event(
    organizer: string,
    name: string,
    description: string,
    venue: string,
    date_unix: bigint,
    funding_goal: bigint,
    tiers: TierInput[],
    opts: SignerOptions
  ): Promise<number> {
    const op = this.contract.call(
      "create_event",
      addressToScVal(organizer),
      nativeToScVal(name, { type: "string" }),
      nativeToScVal(description, { type: "string" }),
      nativeToScVal(venue, { type: "string" }),
      nativeToScVal(date_unix, { type: "u64" }),
      nativeToScVal(funding_goal, { type: "i128" }),
      tierInputsToScVal(tiers)
    );
    const result = await this.invoke(op, opts);
    return scValToNative(result) as number;
  }

  /**
   * Organizer corrects an event's name, description, venue, or date after
   * creation. Reuses `create_event`'s validation, and is blocked once any
   * tier has sold at least one ticket.
   */
  async update_event_details(
    organizer: string,
    event_id: number,
    name: string,
    description: string,
    venue: string,
    date_unix: bigint,
    opts: SignerOptions
  ): Promise<void> {
    const op = this.contract.call(
      "update_event_details",
      addressToScVal(organizer),
      nativeToScVal(event_id, { type: "u32" }),
      nativeToScVal(name, { type: "string" }),
      nativeToScVal(description, { type: "string" }),
      nativeToScVal(venue, { type: "string" }),
      nativeToScVal(date_unix, { type: "u64" })
    );
    await this.invoke(op, opts);
  }

  /**
   * Buyer purchases a ticket in a given tier.
   * Transfers `tier.price` USDC from buyer to the contract.
   * @returns The new ticket ID.
   */
  async buy_ticket(
    buyer: string,
    event_id: number,
    tier_index: number,
    opts: SignerOptions
  ): Promise<number> {
    const op = this.contract.call(
      "buy_ticket",
      addressToScVal(buyer),
      nativeToScVal(event_id, { type: "u32" }),
      nativeToScVal(tier_index, { type: "u32" })
    );
    const result = await this.invoke(op, opts);
    return scValToNative(result) as number;
  }

  /**
   * Buyer purchases `quantity` tickets in one tier in a single transaction.
   * Transfers `tier.price * quantity` USDC from buyer to the contract.
   * @returns The new ticket IDs, in order.
   */
  async buy_tickets(
    buyer: string,
    event_id: number,
    tier_index: number,
    quantity: number,
    opts: SignerOptions
  ): Promise<number[]> {
    const op = this.contract.call(
      "buy_tickets",
      addressToScVal(buyer),
      nativeToScVal(event_id, { type: "u32" }),
      nativeToScVal(tier_index, { type: "u32" }),
      nativeToScVal(quantity, { type: "u32" })
    );
    const result = await this.invoke(op, opts);
    return scValToNative(result) as number[];
  }

  /**
   * Organizer checks in (redeems) a ticket at the door.
   */
  async redeem_ticket(
    organizer: string,
    event_id: number,
    ticket_id: number,
    opts: SignerOptions
  ): Promise<void> {
    const op = this.contract.call(
      "redeem_ticket",
      addressToScVal(organizer),
      nativeToScVal(event_id, { type: "u32" }),
      nativeToScVal(ticket_id, { type: "u32" })
    );
    await this.invoke(op, opts);
  }

  /**
   * Organizer closes an event, transitioning it from Active to Ended.
   * Blocks further ticket purchases and sponsorships, and is the
   * prerequisite for `payout`.
   */
  async end_event(
    organizer: string,
    event_id: number,
    opts: SignerOptions
  ): Promise<void> {
    const op = this.contract.call(
      "end_event",
      addressToScVal(organizer),
      nativeToScVal(event_id, { type: "u32" })
    );
    await this.invoke(op, opts);
  }

  /**
   * Organizer cancels an Active event. Funds stay in the contract; each
   * ticket holder and sponsor then withdraws their own refund with
   * `claim_ticket_refund` / `claim_sponsorship_refund`.
   */
  async cancel_event(
    organizer: string,
    event_id: number,
    opts: SignerOptions
  ): Promise<void> {
    const op = this.contract.call(
      "cancel_event",
      addressToScVal(organizer),
      nativeToScVal(event_id, { type: "u32" })
    );
    await this.invoke(op, opts);
  }

  /**
   * Owner of a ticket for a Cancelled event withdraws its tier price.
   * A ticket checked in before the cancellation isn't refunded.
   * @returns The amount refunded, in USDC stroops.
   */
  async claim_ticket_refund(
    owner: string,
    event_id: number,
    ticket_id: number,
    opts: SignerOptions
  ): Promise<bigint> {
    const op = this.contract.call(
      "claim_ticket_refund",
      addressToScVal(owner),
      nativeToScVal(event_id, { type: "u32" }),
      nativeToScVal(ticket_id, { type: "u32" })
    );
    const result = await this.invoke(op, opts);
    return scValToNative(result) as bigint;
  }

  /**
   * Owner refunds several of their tickets for a Cancelled event in one
   * transaction. All-or-nothing: if any ticket can't be refunded, none are.
   * An empty list returns zero.
   * @returns The total amount refunded, in USDC stroops.
   */
  async batch_claim_ticket_refunds(
    owner: string,
    event_id: number,
    ticket_ids: number[],
    opts: SignerOptions
  ): Promise<bigint> {
    const op = this.contract.call(
      "batch_claim_ticket_refunds",
      addressToScVal(owner),
      nativeToScVal(event_id, { type: "u32" }),
      xdr.ScVal.scvVec(
        ticket_ids.map((id) => nativeToScVal(id, { type: "u32" }))
      )
    );
    const result = await this.invoke(op, opts);
    return scValToNative(result) as bigint;
  }

  /**
   * Sponsor of a Cancelled event withdraws everything they contributed,
   * summed across all their sponsorships.
   * @returns The amount refunded, in USDC stroops.
   */
  async claim_sponsorship_refund(
    sponsor: string,
    event_id: number,
    opts: SignerOptions
  ): Promise<bigint> {
    const op = this.contract.call(
      "claim_sponsorship_refund",
      addressToScVal(sponsor),
      nativeToScVal(event_id, { type: "u32" })
    );
    const result = await this.invoke(op, opts);
    return scValToNative(result) as bigint;
  }

  /**
   * Sponsor claims their basis-point share of ticket revenue after the event
   * ends. Organizer payouts made before this call reduce the available balance.
   * @returns The amount distributed, in USDC stroops.
   */
  async claim_sponsor_revenue(
    sponsor: string,
    event_id: number,
    opts: SignerOptions
  ): Promise<bigint> {
    const op = this.contract.call(
      "claim_sponsor_revenue",
      addressToScVal(sponsor),
      nativeToScVal(event_id, { type: "u32" })
    );
    const result = await this.invoke(op, opts);
    return scValToNative(result) as bigint;
  }

  /**
   * Sponsor contributes USDC to an event.
   * Contribution is recorded publicly against the sponsor's address.
   */
  async sponsor_event(
    sponsor: string,
    event_id: number,
    amount: bigint,
    opts: SignerOptions
  ): Promise<void> {
    const op = this.contract.call(
      "sponsor_event",
      addressToScVal(sponsor),
      nativeToScVal(event_id, { type: "u32" }),
      nativeToScVal(amount, { type: "i128" })
    );
    await this.invoke(op, opts);
  }

  /**
   * Transfers ticket ownership from the current owner to a new address.
   */
  async transfer_ticket(
    from: string,
    event_id: number,
    ticket_id: number,
    to: string,
    opts: SignerOptions
  ): Promise<void> {
    const op = this.contract.call(
      "transfer_ticket",
      addressToScVal(from),
      nativeToScVal(event_id, { type: "u32" }),
      nativeToScVal(ticket_id, { type: "u32" }),
      addressToScVal(to)
    );
    await this.invoke(op, opts);
  }

  /**
   * Organizer sets (or replaces) the resale rules for an event: a maximum
   * resale price and a royalty percentage (in basis points) taken from
   * every paid resale via `resell_ticket`.
   */
  async set_resale_rules(
    organizer: string,
    event_id: number,
    max_price: bigint,
    royalty_bps: number,
    opts: SignerOptions
  ): Promise<void> {
    const op = this.contract.call(
      "set_resale_rules",
      addressToScVal(organizer),
      nativeToScVal(event_id, { type: "u32" }),
      nativeToScVal(max_price, { type: "i128" }),
      nativeToScVal(royalty_bps, { type: "u32" })
    );
    await this.invoke(op, opts);
  }

  /**
   * Transfers ticket ownership from `from` to `to`, paid according to the
   * event's resale rules. A `price` of exactly 0 is always a free transfer
   * (equivalent to `transfer_ticket`), whether or not resale rules are
   * configured — resale rules cap what a *paid* resale may charge, they
   * don't block a free gift. With resale rules set and a nonzero price,
   * the price must be positive and capped at the configured max price;
   * both `from` and `to` must sign.
   */
  async resell_ticket(
    from: string,
    event_id: number,
    ticket_id: number,
    to: string,
    price: bigint,
    opts: SignerOptions
  ): Promise<void> {
    const op = this.contract.call(
      "resell_ticket",
      addressToScVal(from),
      nativeToScVal(event_id, { type: "u32" }),
      nativeToScVal(ticket_id, { type: "u32" }),
      addressToScVal(to),
      nativeToScVal(price, { type: "i128" })
    );
    await this.invoke(op, opts);
  }

  /**
   * Admin halts all state-changing contract functions in an emergency.
   * Read-only queries continue to work while paused.
   */
  async pause(admin: string, opts: SignerOptions): Promise<void> {
    const op = this.contract.call("pause", addressToScVal(admin));
    await this.invoke(op, opts);
  }

  /**
   * Admin resumes normal contract operations after an emergency pause.
   */
  async unpause(admin: string, opts: SignerOptions): Promise<void> {
    const op = this.contract.call("unpause", addressToScVal(admin));
    await this.invoke(op, opts);
  }

  /**
   * Organizer pauses a single event, blocking ticket purchases,
   * sponsorships, and resales on that event, independent of the
   * contract-wide pause.
   */
  async pause_event(
    organizer: string,
    event_id: number,
    opts: SignerOptions
  ): Promise<void> {
    const op = this.contract.call(
      "pause_event",
      addressToScVal(organizer),
      nativeToScVal(event_id, { type: "u32" })
    );
    await this.invoke(op, opts);
  }

  /**
   * Organizer resumes an event paused via `pause_event`.
   */
  async unpause_event(
    organizer: string,
    event_id: number,
    opts: SignerOptions
  ): Promise<void> {
    const op = this.contract.call(
      "unpause_event",
      addressToScVal(organizer),
      nativeToScVal(event_id, { type: "u32" })
    );
    await this.invoke(op, opts);
  }

  /**
   * Current admin rotates the admin role to `new_admin`. Takes effect
   * immediately: `new_admin` does not need to accept, so double-check it.
   */
  async set_admin(
    current_admin: string,
    new_admin: string,
    opts: SignerOptions
  ): Promise<void> {
    const op = this.contract.call(
      "set_admin",
      addressToScVal(current_admin),
      addressToScVal(new_admin)
    );
    await this.invoke(op, opts);
  }

  /**
   * Current admin proposes `proposed` as the next admin. Nothing changes
   * until `proposed` calls `accept_admin`.
   */
  async propose_admin(
    current_admin: string,
    proposed: string,
    opts: SignerOptions
  ): Promise<void> {
    const op = this.contract.call(
      "propose_admin",
      addressToScVal(current_admin),
      addressToScVal(proposed)
    );
    await this.invoke(op, opts);
  }

  /**
   * The proposed admin accepts a pending `propose_admin` proposal, rotating
   * the admin role to themselves. `opts.signer` must be `proposed`.
   */
  async accept_admin(proposed: string, opts: SignerOptions): Promise<void> {
    const op = this.contract.call("accept_admin", addressToScVal(proposed));
    await this.invoke(op, opts);
  }

  /**
   * Organizer disburses `amount` USDC from the event balance to `recipient`.
   * Only callable on an Ended event.
   */
  async payout(
    organizer: string,
    event_id: number,
    recipient: string,
    amount: bigint,
    opts: SignerOptions
  ): Promise<void> {
    const op = this.contract.call(
      "payout",
      addressToScVal(organizer),
      nativeToScVal(event_id, { type: "u32" }),
      addressToScVal(recipient),
      nativeToScVal(amount, { type: "i128" })
    );
    await this.invoke(op, opts);
  }

  /**
   * Organizer disburses USDC from an Ended event's balance to several
   * recipients in one transaction: `amounts[i]` goes to `recipients[i]`.
   * All-or-nothing: if any pair fails `payout`'s checks, none are paid.
   * @returns The total amount disbursed, in USDC stroops.
   */
  async batch_payout(
    organizer: string,
    event_id: number,
    recipients: string[],
    amounts: bigint[],
    opts: SignerOptions
  ): Promise<bigint> {
    const op = this.contract.call(
      "batch_payout",
      addressToScVal(organizer),
      nativeToScVal(event_id, { type: "u32" }),
      xdr.ScVal.scvVec(recipients.map(addressToScVal)),
      xdr.ScVal.scvVec(
        amounts.map((amount) => nativeToScVal(amount, { type: "i128" }))
      )
    );
    const result = await this.invoke(op, opts);
    return scValToNative(result) as bigint;
  }

  /**
   * Keeps an event's storage alive by bumping its TTL. Callable by anyone —
   * unlike the other write methods above, this one requires no particular
   * caller identity, so `opts.signer` only needs to fund the transaction fee.
   */
  async bump_event_ttl(event_id: number, opts: SignerOptions): Promise<void> {
    const op = this.contract.call(
      "bump_event_ttl",
      nativeToScVal(event_id, { type: "u32" })
    );
    await this.invoke(op, opts);
  }

  // ─── Read-only queries ─────────────────────────────────────────────────────

  /** Fetch full event details by ID. */
  async get_event(event_id: number): Promise<NovaEvent> {
    const op = this.contract.call(
      "get_event",
      nativeToScVal(event_id, { type: "u32" })
    );
    const result = await this.query(op);
    return scValToEvent(result);
  }

  /** Fetch all ticket tiers for an event. */
  async get_tiers(event_id: number): Promise<TicketTier[]> {
    const op = this.contract.call(
      "get_tiers",
      nativeToScVal(event_id, { type: "u32" })
    );
    const result = await this.query(op);
    const vec = result.vec() ?? [];
    return vec.map(scValToTicketTier);
  }

  /** Returns the number of tickets still available for a tier. */
  async get_tier_availability(
    event_id: number,
    tier_index: number
  ): Promise<number> {
    const op = this.contract.call(
      "get_tier_availability",
      nativeToScVal(event_id, { type: "u32" }),
      nativeToScVal(tier_index, { type: "u32" })
    );
    const result = await this.query(op);
    return scValToNative(result) as number;
  }

  /** Fetch a specific ticket by event ID and ticket ID. */
  async get_ticket(event_id: number, ticket_id: number): Promise<Ticket> {
    const op = this.contract.call(
      "get_ticket",
      nativeToScVal(event_id, { type: "u32" }),
      nativeToScVal(ticket_id, { type: "u32" })
    );
    const result = await this.query(op);
    return scValToTicket(result);
  }

  /** Fetch all sponsorships for an event. */
  async get_sponsorships(event_id: number): Promise<Sponsorship[]> {
    const op = this.contract.call(
      "get_sponsorships",
      nativeToScVal(event_id, { type: "u32" })
    );
    const result = await this.query(op);
    const vec = result.vec() ?? [];
    return vec.map(scValToSponsorship);
  }

  /** Returns the IDs of every event created by `organizer` (empty if none). */
  async get_events_by_organizer(organizer: string): Promise<number[]> {
    const op = this.contract.call(
      "get_events_by_organizer",
      addressToScVal(organizer)
    );
    const result = await this.query(op);
    return scValToNative(result) as number[];
  }

  /**
   * Returns the subset of `organizer`'s events currently in `status`
   * (empty if none match).
   */
  async get_organizer_events_by_status(
    organizer: string,
    status: EventStatus
  ): Promise<number[]> {
    const op = this.contract.call(
      "get_organizer_events_by_status",
      addressToScVal(organizer),
      eventStatusToScVal(status)
    );
    const result = await this.query(op);
    return scValToNative(result) as number[];
  }

  /**
   * Paginated form of `get_events_by_organizer`: returns up to `limit`
   * (capped at 100 by the contract) event IDs starting at `offset`.
   * An `offset` past the end returns an empty array.
   */
  async get_events_by_org_paged(
    organizer: string,
    offset: number,
    limit: number
  ): Promise<number[]> {
    const op = this.contract.call(
      "get_events_by_org_paged",
      addressToScVal(organizer),
      nativeToScVal(offset, { type: "u32" }),
      nativeToScVal(limit, { type: "u32" })
    );
    const result = await this.query(op);
    return scValToNative(result) as number[];
  }

  /**
   * Paginated form of `get_organizer_events_by_status`: returns up to
   * `limit` (capped at 100 by the contract) matching event IDs starting
   * at `offset`. An `offset` past the end returns an empty array.
   */
  async get_org_events_by_status_paged(
    organizer: string,
    status: EventStatus,
    offset: number,
    limit: number
  ): Promise<number[]> {
    const op = this.contract.call(
      "get_org_events_by_status_paged",
      addressToScVal(organizer),
      eventStatusToScVal(status),
      nativeToScVal(offset, { type: "u32" }),
      nativeToScVal(limit, { type: "u32" })
    );
    const result = await this.query(op);
    return scValToNative(result) as number[];
  }

  /** Returns the total number of events created. */
  async event_count(): Promise<number> {
    const op = this.contract.call("event_count");
    const result = await this.query(op);
    return scValToNative(result) as number;
  }

  /** Returns the total number of tickets sold for an event. */
  async ticket_count(event_id: number): Promise<number> {
    const op = this.contract.call(
      "ticket_count",
      nativeToScVal(event_id, { type: "u32" })
    );
    const result = await this.query(op);
    return scValToNative(result) as number;
  }

  /** Returns the USDC token contract address configured during initialize. */
  async get_token(): Promise<string> {
    const op = this.contract.call("get_token");
    const result = await this.query(op);
    return Address.fromScVal(result).toString();
  }

  /** Returns the admin address configured during initialize. */
  async get_admin(): Promise<string> {
    const op = this.contract.call("get_admin");
    const result = await this.query(op);
    return Address.fromScVal(result).toString();
  }

  /** Returns the contract's semantic version, e.g. "1.1.0". */
  async get_contract_version(): Promise<string> {
    const op = this.contract.call("get_contract_version");
    const result = await this.query(op);
    return scValToNative(result) as string;
  }

  /** Returns the contract's hardcoded public input bounds. */
  async get_limits(): Promise<ContractLimits> {
    const op = this.contract.call("get_limits");
    const result = await this.query(op);
    return scValToContractLimits(result);
  }

  /** Returns whether the contract is currently paused. */
  async is_paused(): Promise<boolean> {
    const op = this.contract.call("is_paused");
    const result = await this.query(op);
    return scValToNative(result) as boolean;
  }

  /** Returns whether a specific event is paused by its organizer. */
  async is_event_paused(event_id: number): Promise<boolean> {
    const op = this.contract.call(
      "is_event_paused",
      nativeToScVal(event_id, { type: "u32" })
    );
    const result = await this.query(op);
    return scValToNative(result) as boolean;
  }

  /** Fetch every payout disbursed for an event. */
  async get_payouts(event_id: number): Promise<Payout[]> {
    const op = this.contract.call(
      "get_payouts",
      nativeToScVal(event_id, { type: "u32" })
    );
    const result = await this.query(op);
    const vec = result.vec() ?? [];
    return vec.map(scValToPayout);
  }

  /** Fetch every resale royalty recorded for an event. */
  async get_royalties(event_id: number): Promise<Royalty[]> {
    const op = this.contract.call(
      "get_royalties",
      nativeToScVal(event_id, { type: "u32" })
    );
    const result = await this.query(op);
    const vec = result.vec() ?? [];
    return vec.map(scValToRoyalty);
  }

  /**
   * Returns the current USDC balance (in stroops) held by the contract for an event.
   */
  async get_balance(event_id: number): Promise<bigint> {
    const op = this.contract.call(
      "get_balance",
      nativeToScVal(event_id, { type: "u32" })
    );
    const result = await this.query(op);
    return scValToNative(result) as bigint;
  }

  /** Returns the resale rules configured for an event, or null if none are set. */
  async get_resale_rules(event_id: number): Promise<ResaleRules | null> {
    const op = this.contract.call(
      "get_resale_rules",
      nativeToScVal(event_id, { type: "u32" })
    );
    const result = await this.query(op);
    if (result.switch().name === "scvVoid") {
      return null;
    }
    return scValToResaleRules(result);
  }

  /**
   * Returns an aggregated financial summary of an event: ticket revenue,
   * sponsorship total, total collected, total paid out, current balance, and
   * total resale royalties paid directly to the organizer.
   */
  async get_event_summary(event_id: number): Promise<EventSummary> {
    const op = this.contract.call(
      "get_event_summary",
      nativeToScVal(event_id, { type: "u32" })
    );
    const result = await this.query(op);
    return scValToEventSummary(result);
  }

  /**
   * Returns whether a ticket's refund has already been claimed via
   * claim_ticket_refund. False for a ticket on an event that was never
   * cancelled, or that hasn't had its refund claimed yet.
   */
  async is_ticket_refunded(event_id: number, ticket_id: number): Promise<boolean> {
    const op = this.contract.call(
      "is_ticket_refunded",
      nativeToScVal(event_id, { type: "u32" }),
      nativeToScVal(ticket_id, { type: "u32" })
    );
    const result = await this.query(op);
    return scValToNative(result) as boolean;
  }

  /**
   * Returns whether a sponsor's refund has already been claimed via
   * claim_sponsorship_refund. False for an event that was never cancelled,
   * or that this sponsor hasn't claimed a refund from yet.
   */
  async is_sponsor_refunded(event_id: number, sponsor: string): Promise<boolean> {
    const op = this.contract.call(
      "is_sponsor_refunded",
      nativeToScVal(event_id, { type: "u32" }),
      addressToScVal(sponsor)
    );
    const result = await this.query(op);
    return scValToNative(result) as boolean;
  }

  /**
   * Returns the sponsor's share of total sponsorship for an event in basis points
   * (1 bp = 0.01%, 10_000 bp = 100%).
   */
  async get_sponsor_share(event_id: number, sponsor: string): Promise<bigint> {
    const op = this.contract.call(
      "get_sponsor_share",
      nativeToScVal(event_id, { type: "u32" }),
      addressToScVal(sponsor)
    );
    const result = await this.query(op);
    return scValToNative(result) as bigint;
  }
}
