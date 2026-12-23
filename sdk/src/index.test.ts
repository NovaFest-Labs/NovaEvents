import { describe, it, expect } from "vitest";
import { Address } from "@stellar/stellar-sdk";
import {
  TierInput,
  TicketTier,
  EventStatus,
  NovaEvent,
  Ticket,
  Sponsorship,
  Payout,
  Royalty,
  ResaleRules,
  EventSummary,
  ContractLimits,
  EventStatus as EventStatusType,
} from "./index";

// Re-export internal helpers for testing
// These are the private functions we need to test

import { nativeToScVal, scValToNative, xdr } from "@stellar/stellar-sdk";

// Option<u32> re-encoders matching the SDK's encoding of Option<u32> as a
// zero- or one-element vector, mirroring the private helpers in index.ts.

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

function addressToScVal(address: string): xdr.ScVal {
  return nativeToScVal(Address.fromString(address), { type: "address" });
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

// Helper to create mock ScVal objects for testing decoders
function createMockScVal<K extends string>(
  entries: Record<K, unknown>
): xdr.ScVal {
  const mapEntries = Object.entries(entries).map(
    ([key, value]) =>
      new xdr.ScMapEntry({
        key: xdr.ScVal.scvSymbol(key),
        val: nativeToScVal(value),
      })
  );
  return xdr.ScVal.scvMap(mapEntries);
}

describe("XDR Encoding", () => {
  describe("addressToScVal", () => {
    it("encodes a Stellar address correctly", () => {
      const address = "GAAAAAAAAAAAAAAAAAAAAAAA";
      const result = addressToScVal(address);

      expect(result.type()).toBe(xdr.ScValType.SC_ADDRESS);
      const addr = result.address();
      expect(addr?.accountId()?.strKey()).toBe(address);
    });
  });

  describe("tierInputToScVal", () => {
    it("encodes a TierInput correctly", () => {
      const tier: TierInput = {
        name: "VIP",
        price: 100000000n, // 10 USDC
        supply_cap: 100,
      };

      const result = tierInputToScVal(tier);

      expect(result.type()).toBe(xdr.ScValType.SC_MAP);
      const native = scValToNative(result) as Record<string, unknown>;
      expect(native.name).toBe("VIP");
      expect(native.price).toBe(100000000n);
      expect(native.supply_cap).toBe(100);
    });

    it("handles tier with per-buyer cap", () => {
      const tier: TierInput = {
        name: "Early Bird",
        price: 50000000n, // 5 USDC
        supply_cap: 50,
        max_per_buyer: 2,
      };

      const result = tierInputToScVal(tier);

      expect(result.type()).toBe(xdr.ScValType.SC_MAP);
      const native = scValToNative(result) as Record<string, unknown>;
      expect(native.name).toBe("Early Bird");
      expect(native.supply_cap).toBe(50);
      const cap = native.max_per_buyer as unknown[];
      expect(Array.isArray(cap)).toBe(true);
      expect(cap.length).toBe(1);
      expect(Number(cap[0])).toBe(2);
    });

    it("omits the per-buyer cap when it is not set", () => {
      const tier: TierInput = {
        name: "General",
        price: 10000000n,
        supply_cap: 100,
      };

      const result = tierInputToScVal(tier);

      expect(result.type()).toBe(xdr.ScValType.SC_MAP);
      const native = scValToNative(result) as Record<string, unknown>;
      const cap = native.max_per_buyer as unknown[];
      expect(Array.isArray(cap)).toBe(true);
      expect(cap.length).toBe(0);
    });
  });

  describe("tierInputsToScVal", () => {
    it("encodes an array of tiers correctly", () => {
      const tiers: TierInput[] = [
        { name: "General", price: 10000000n, supply_cap: 500 },
        { name: "VIP", price: 50000000n, supply_cap: 50 },
      ];

      const result = tierInputsToScVal(tiers);

      expect(result.type()).toBe(xdr.ScValType.SC_VEC);
      const vec = result.vec();
      expect(vec?.length).toBe(2);
    });
  });

  describe("eventStatusToScVal", () => {
    it("encodes Active status", () => {
      const result = eventStatusToScVal("Active");
      expect(result.type()).toBe(xdr.ScValType.SC_VEC);
    });

    it("encodes Ended status", () => {
      const result = eventStatusToScVal("Ended");
      expect(result.type()).toBe(xdr.ScValType.SC_VEC);
    });

    it("encodes Cancelled status", () => {
      const result = eventStatusToScVal("Cancelled");
      expect(result.type()).toBe(xdr.ScValType.SC_VEC);
    });
  });
});

describe("XDR Decoding", () => {
  describe("scValToEvent", () => {
    it("decodes a NovaEvent correctly", () => {
      const mockVal = createMockScVal({
        organizer: new Address("GAAAAAAAAAAAAAAAAAAAAAAA"),
        name: "Test Event",
        description: "A test event",
        venue: "Test Venue",
        date_unix: 1700000000n,
        funding_goal: 1000000000n,
        balance: 500000000n,
        status: "Active",
      });

      const result = scValToEvent(mockVal);

      expect(result.organizer).toBe("GAAAAAAAAAAAAAAAAAAAAAAA");
      expect(result.name).toBe("Test Event");
      expect(result.description).toBe("A test event");
      expect(result.venue).toBe("Test Venue");
      expect(result.date_unix).toBe(1700000000n);
      expect(result.funding_goal).toBe(1000000000n);
      expect(result.balance).toBe(500000000n);
      expect(result.status).toBe("Active");
    });
  });

  describe("scValToTicketTier", () => {
    it("decodes a TicketTier correctly", () => {
      const mockVal = createMockScVal({
        name: "VIP",
        price: 100000000n,
        supply_cap: 100,
        tickets_sold: 50,
        max_per_buyer: [2],
      });

      const result = scValToTicketTier(mockVal);

      expect(result.name).toBe("VIP");
      expect(result.price).toBe(100000000n);
      expect(result.supply_cap).toBe(100);
      expect(result.tickets_sold).toBe(50);
      expect(result.max_per_buyer).toBe(2);
    });

    it("decodes tier with zero sales", () => {
      const mockVal = createMockScVal({
        name: "Early Bird",
        price: 50000000n,
        supply_cap: 100,
        tickets_sold: 0,
        max_per_buyer: [],
      });

      const result = scValToTicketTier(mockVal);

      expect(result.tickets_sold).toBe(0);
      expect(result.max_per_buyer).toBeNull();
    });
  });

  describe("scValToTicket", () => {
    it("decodes a Ticket correctly", () => {
      const mockVal = createMockScVal({
        event_id: 1,
        tier_index: 0,
        owner: new Address("GAAAAAAAAAAAAAAAAAAAAAAA"),
        redeemed: false,
      });

      const result = scValToTicket(mockVal);

      expect(result.event_id).toBe(1);
      expect(result.tier_index).toBe(0);
      expect(result.owner).toBe("GAAAAAAAAAAAAAAAAAAAAAAA");
      expect(result.redeemed).toBe(false);
    });

    it("decodes a redeemed ticket", () => {
      const mockVal = createMockScVal({
        event_id: 5,
        tier_index: 2,
        owner: new Address("GBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBBB"),
        redeemed: true,
      });

      const result = scValToTicket(mockVal);

      expect(result.redeemed).toBe(true);
    });
  });

  describe("scValToSponsorship", () => {
    it("decodes a Sponsorship correctly", () => {
      const mockVal = createMockScVal({
        sponsor: new Address("GAAAAAAAAAAAAAAAAAAAAAAA"),
        amount: 1000000000n,
      });

      const result = scValToSponsorship(mockVal);

      expect(result.sponsor).toBe("GAAAAAAAAAAAAAAAAAAAAAAA");
      expect(result.amount).toBe(1000000000n);
    });
  });

  describe("scValToPayout", () => {
    it("decodes a Payout correctly", () => {
      const mockVal = createMockScVal({
        recipient: new Address("GAAAAAAAAAAAAAAAAAAAAAAA"),
        amount: 500000000n,
      });

      const result = scValToPayout(mockVal);

      expect(result.recipient).toBe("GAAAAAAAAAAAAAAAAAAAAAAA");
      expect(result.amount).toBe(500000000n);
    });
  });

  describe("scValToRoyalty", () => {
    it("decodes a Royalty correctly", () => {
      const mockVal = createMockScVal({
        ticket_id: 42,
        amount: 1000000n,
      });

      const result = scValToRoyalty(mockVal);

      expect(result.ticket_id).toBe(42);
      expect(result.amount).toBe(1000000n);
    });
  });

  describe("scValToResaleRules", () => {
    it("decodes resale rules correctly", () => {
      const mockVal = createMockScVal({
        max_price: 200000000n,
        royalty_bps: 500, // 5%
      });

      const result = scValToResaleRules(mockVal);

      expect(result.max_price).toBe(200000000n);
      expect(result.royalty_bps).toBe(500);
    });

    it("handles void resale rules (no rules set)", () => {
      // When resale rules aren't set, the contract returns void
      const voidVal = xdr.ScVal.scvVoid();
      const result = scValToResaleRules(voidVal);

      // The decoder should handle void gracefully
      expect(result).toBeDefined();
    });
  });

  describe("scValToEventSummary", () => {
    it("decodes EventSummary correctly and validates invariant", () => {
      const mockVal = createMockScVal({
        ticket_revenue: 1000000000n,
        sponsorship_total: 500000000n,
        total_collected: 1500000000n,
        total_paid_out: 300000000n,
        balance: 1000000000n,
        refunded_total: 100000000n,
        royalty_total: 100000000n,
      });

      const result = scValToEventSummary(mockVal);

      expect(result.ticket_revenue).toBe(1000000000n);
      expect(result.sponsorship_total).toBe(500000000n);
      expect(result.total_collected).toBe(1500000000n);
      expect(result.total_paid_out).toBe(300000000n);
      expect(result.balance).toBe(1000000000n);
      expect(result.refunded_total).toBe(100000000n);
      expect(result.royalty_total).toBe(100000000n);

      // Verify invariant: total_collected == total_paid_out + refunded_total + balance
      expect(result.total_collected).toBe(
        result.total_paid_out + result.refunded_total + result.balance
      );
    });

    it("handles zero values", () => {
      const mockVal = createMockScVal({
        ticket_revenue: 0n,
        sponsorship_total: 0n,
        total_collected: 0n,
        total_paid_out: 0n,
        balance: 0n,
        refunded_total: 0n,
        royalty_total: 0n,
      });

      const result = scValToEventSummary(mockVal);

      expect(result.total_collected).toBe(0n);
      expect(result.total_collected).toBe(
        result.total_paid_out + result.refunded_total + result.balance
      );
    });
  });

  describe("scValToContractLimits", () => {
    it("decodes ContractLimits correctly", () => {
      const mockVal = createMockScVal({
        max_tiers: 10,
        max_sponsorships: 100,
        max_payouts: 50,
        max_royalties: 200,
        max_events_per_organizer: 20,
        max_name_len: 100,
        max_description_len: 1000,
        max_venue_len: 200,
      });

      const result = scValToContractLimits(mockVal);

      expect(result.max_tiers).toBe(10);
      expect(result.max_sponsorships).toBe(100);
      expect(result.max_payouts).toBe(50);
      expect(result.max_royalties).toBe(200);
      expect(result.max_events_per_organizer).toBe(20);
      expect(result.max_name_len).toBe(100);
      expect(result.max_description_len).toBe(1000);
      expect(result.max_venue_len).toBe(200);
    });
  });
});

describe("Status Encoding", () => {
  it("encodes and decodes all event statuses consistently", () => {
    const statuses: EventStatus[] = ["Active", "Ended", "Cancelled"];

    for (const status of statuses) {
      const encoded = eventStatusToScVal(status);
      const decoded = scValToNative(encoded);

      // The encoded status is a vector with one symbol
      expect(decoded).toContain(status);
    }
  });
});

describe("Edge Cases", () => {
  it("handles large tier price values", () => {
    const tier: TierInput = {
      name: "Premium",
      price: 1000000000000n, // Very large value
      supply_cap: 1,
    };

    const encoded = tierInputToScVal(tier);
    const native = scValToNative(encoded) as Record<string, unknown>;

    expect(native.price).toBe(1000000000000n);
  });

  it("handles zero price tiers (free events)", () => {
    const tier: TierInput = {
      name: "Free",
      price: 0n,
      supply_cap: 100,
    };

    const encoded = tierInputToScVal(tier);
    const native = scValToNative(encoded) as Record<string, unknown>;

    expect(native.price).toBe(0n);
  });

  it("handles maximum supply cap", () => {
    const tier: TierInput = {
      name: "Unlimited",
      price: 10000000n,
      supply_cap: 4294967295, // u32 max
    };

    const encoded = tierInputToScVal(tier);
    const native = scValToNative(encoded) as Record<string, unknown>;

    expect(native.supply_cap).toBe(4294967295);
  });
});