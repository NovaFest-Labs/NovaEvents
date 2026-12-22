/**
 * End-to-End Smoke Test for NovaEvents SDK
 *
 * This test performs a write operation (create_event) and a read operation (get_event)
 * against a deployed contract using the SDK.
 *
 * Prerequisites:
 * - Environment variables must be set:
 *   - TEST_RPC_URL: Soroban RPC endpoint
 *   - TEST_NETWORK_PASSPHRASE: Network passphrase
 *   - TEST_CONTRACT_ID: Deployed contract ID
 *   - TEST_SECRET: Secret key for signing
 *   - TEST_ACCOUNT: Public key of the signer
 *   - TEST_NETWORK: "local" or "testnet"
 */

import { describe, it, expect, beforeAll } from "vitest";
import { Keypair, nativeToScVal, xdr, Address } from "@stellar/stellar-sdk";
import {
  NovaEventsClient,
  TierInput,
  EventStatus,
} from "./index";

// Test configuration from environment
const rpcUrl = process.env.TEST_RPC_URL;
const networkPassphrase = process.env.TEST_NETWORK_PASSPHRASE;
const contractId = process.env.TEST_CONTRACT_ID;
const secret = process.env.TEST_SECRET;
const network = process.env.TEST_NETWORK || "local";

describe.skipIf(!rpcUrl || !contractId || !secret)("SDK E2E Smoke Test", () => {
  let client: NovaEventsClient;
  let keypair: Keypair;
  let testEventId: number;

  beforeAll(() => {
    // Validate required environment
    if (!rpcUrl || !networkPassphrase || !contractId || !secret) {
      throw new Error(
        "Missing required environment variables: TEST_RPC_URL, TEST_NETWORK_PASSPHRASE, TEST_CONTRACT_ID, TEST_SECRET"
      );
    }

    keypair = Keypair.fromSecret(secret);
    client = new NovaEventsClient({
      rpcUrl,
      networkPassphrase,
      contractId,
    });

    console.log(`Testing against ${network} at ${rpcUrl}`);
    console.log(`Contract: ${contractId}`);
    console.log(`Signer: ${keypair.publicKey()}`);
  });

  describe("Write Operations", () => {
    it("should create a new event", async () => {
      const organizer = keypair.publicKey();
      const tiers: TierInput[] = [
        { name: "General Admission", price: 10_000_000n, supply_cap: 100 }, // 10 USDC
        { name: "VIP", price: 50_000_000n, supply_cap: 20 }, // 50 USDC
      ];

      const result = await client.create_event(
        organizer,
        "E2E Test Event",
        "A test event created by the E2E smoke test",
        "Test Venue",
        BigInt(Math.floor(Date.now() / 1000) + 86400), // Tomorrow
        100_000_000n, // 100 USDC funding goal
        tiers,
        { signer: keypair }
      );

      expect(typeof result).toBe("number");
      expect(result).toBeGreaterThanOrEqual(0);
      testEventId = result;

      console.log(`Created event with ID: ${result}`);
    }, 60000); // 60 second timeout for network operations
  });

  describe("Read Operations", () => {
    it("should fetch the created event", async () => {
      const event = await client.get_event(testEventId);

      expect(event).toBeDefined();
      expect(event.name).toBe("E2E Test Event");
      expect(event.description).toBe("A test event created by the E2E smoke test");
      expect(event.venue).toBe("Test Venue");
      expect(event.organizer).toBe(keypair.publicKey());
      expect(event.status).toBe("Active");

      console.log("Event retrieved successfully:", event);
    }, 30000);

    it("should fetch event tiers", async () => {
      const tiers = await client.get_tiers(testEventId);

      expect(tiers).toBeDefined();
      expect(tiers.length).toBe(2);
      expect(tiers[0].name).toBe("General Admission");
      expect(tiers[0].price).toBe(10_000_000n);
      expect(tiers[0].supply_cap).toBe(100);
      expect(tiers[0].tickets_sold).toBe(0);

      expect(tiers[1].name).toBe("VIP");
      expect(tiers[1].price).toBe(50_000_000n);
      expect(tiers[1].supply_cap).toBe(20);
      expect(tiers[1].tickets_sold).toBe(0);

      console.log("Tiers retrieved successfully:", tiers);
    }, 30000);

    it("should get tier availability", async () => {
      const availability = await client.get_tier_availability(testEventId, 0);

      expect(typeof availability).toBe("number");
      expect(availability).toBe(100);

      console.log(`Tier 0 availability: ${availability}`);
    }, 30000);

    it("should get event count", async () => {
      const count = await client.event_count();

      expect(typeof count).toBe("number");
      expect(count).toBeGreaterThan(0);

      console.log(`Total events: ${count}`);
    }, 30000);
  });

  describe("Error Handling", () => {
    it("should fail loudly on invalid event ID", async () => {
      await expect(client.get_event(99999)).rejects.toThrow();
    }, 30000);
  });
});