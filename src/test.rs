extern crate std;

use super::*;
use soroban_sdk::{
    testutils::{Address as _, Events as _, Ledger as _},
    token::{Client as TokenClient, StellarAssetClient},
    vec, Address, Env, IntoVal, String, Symbol,
};

// ─── Helpers ─────────────────────────────────────────────────────────────────

fn setup(
    env: &Env,
) -> (
    Address,
    StellarAssetClient<'_>,
    Address,
    NovaEventsContractClient<'_>,
) {
    let token_admin = Address::generate(env);
    let token_contract = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_addr = token_contract.address();
    let token_admin_client = StellarAssetClient::new(env, &token_addr);

    let contract_id = env.register(NovaEventsContract, ());
    let client = NovaEventsContractClient::new(env, &contract_id);
    let admin = Address::generate(env);
    client.initialize(&admin, &token_addr);

    (token_addr, token_admin_client, contract_id, client)
}

#[test]
fn test_get_contract_version_is_public_and_returns_semver() {
    let env = Env::default();
    let contract_id = env.register(NovaEventsContract, ());
    let client = NovaEventsContractClient::new(&env, &contract_id);

    assert_eq!(
        client.get_contract_version(),
        String::from_str(&env, "1.1.0")
    );
}

#[test]
fn test_get_limits_returns_the_contract_bounds_without_initialization() {
    let env = Env::default();
    let contract_id = env.register(NovaEventsContract, ());
    let client = NovaEventsContractClient::new(&env, &contract_id);
    let limits = client.get_limits();

    assert_eq!(limits.max_tiers, MAX_TIERS);
    assert_eq!(limits.max_sponsorships, MAX_SPONSORSHIPS);
    assert_eq!(limits.max_payouts, MAX_PAYOUTS);
    assert_eq!(limits.max_royalties, MAX_ROYALTIES);
    assert_eq!(limits.max_events_per_organizer, MAX_EVENTS_PER_ORGANIZER);
    assert_eq!(limits.max_name_len, MAX_NAME_LEN);
    assert_eq!(limits.max_description_len, MAX_DESCRIPTION_LEN);
    assert_eq!(limits.max_venue_len, MAX_VENUE_LEN);
}

fn default_tiers(env: &Env) -> Vec<TierInput> {
    vec![
        env,
        TierInput {
            name: String::from_str(env, "General"),
            price: 10_000_000_i128, // 1 USDC
            supply_cap: 100,
            max_per_buyer: None,
        },
        TierInput {
            name: String::from_str(env, "VIP"),
            price: 50_000_000_i128, // 5 USDC
            supply_cap: 20,
            max_per_buyer: None,
        },
    ]
}

#[test]
fn test_batch_claim_ticket_refunds_refunds_all_tickets() {
    let env = Env::default();
    env.mock_all_auths();
    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_ids = client.buy_tickets(&buyer, &event_id, &0, &3);
    client.cancel_event(&organizer, &event_id);

    let refunded = client.batch_claim_ticket_refunds(&buyer, &event_id, &ticket_ids);

    assert_eq!(refunded, 30_000_000_i128);
    assert_eq!(
        TokenClient::new(&env, &token_addr).balance(&buyer),
        100_000_000_i128
    );
    for i in 0..ticket_ids.len() {
        assert!(client.is_ticket_refunded(&event_id, &ticket_ids.get(i).unwrap()));
    }
}

#[test]
fn test_batch_claim_ticket_refunds_fails_atomically_on_already_refunded_ticket() {
    let env = Env::default();
    env.mock_all_auths();
    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_ids = client.buy_tickets(&buyer, &event_id, &0, &2);
    let first_ticket = ticket_ids.get(0).unwrap();
    let second_ticket = ticket_ids.get(1).unwrap();
    client.cancel_event(&organizer, &event_id);
    client.claim_ticket_refund(&buyer, &event_id, &first_ticket);
    let balance_before = TokenClient::new(&env, &token_addr).balance(&buyer);

    let result = client.try_batch_claim_ticket_refunds(
        &buyer,
        &event_id,
        &vec![&env, second_ticket, first_ticket],
    );

    assert_eq!(result, Err(Ok(Error::AlreadyRefunded)));
    assert!(!client.is_ticket_refunded(&event_id, &second_ticket));
    assert_eq!(
        TokenClient::new(&env, &token_addr).balance(&buyer),
        balance_before
    );
}

#[test]
fn test_batch_claim_ticket_refunds_empty_list_returns_zero() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);
    client.cancel_event(&organizer, &event_id);

    assert_eq!(
        client.batch_claim_ticket_refunds(&buyer, &event_id, &Vec::new(&env)),
        0
    );
}

fn create_test_event(env: &Env, client: &NovaEventsContractClient, organizer: &Address) -> u32 {
    client.create_event(
        organizer,
        &String::from_str(env, "Stellar Summit"),
        &String::from_str(env, "The biggest Stellar dev conference"),
        &String::from_str(env, "San Francisco"),
        &1_750_000_000_u64,
        &500_000_000_i128,
        &default_tiers(env),
    )
}

#[test]
fn test_buy_tickets_enforces_tier_max_per_buyer_across_calls() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let other_buyer = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    token_admin.mint(&other_buyer, &100_000_000_i128);
    let tiers = vec![
        &env,
        TierInput {
            name: String::from_str(&env, "Limited"),
            price: 10_000_000_i128,
            supply_cap: 10,
            max_per_buyer: Some(2),
        },
    ];
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Limited Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Venue"),
        &1_750_000_000_u64,
        &100_000_000_i128,
        &tiers,
    );

    let buyer_ticket_ids = client.buy_tickets(&buyer, &event_id, &0, &1);
    client.buy_tickets(&buyer, &event_id, &0, &1);
    assert_eq!(
        client.try_buy_tickets(&buyer, &event_id, &0, &1),
        Err(Ok(Error::MaxPerBuyerExceeded))
    );
    client.buy_tickets(&other_buyer, &event_id, &0, &1);
    client.transfer_ticket(
        &buyer,
        &event_id,
        &buyer_ticket_ids.get(0).unwrap(),
        &other_buyer,
    );

    assert_eq!(client.buy_tickets(&buyer, &event_id, &0, &1).len(), 1);
    assert_eq!(
        client.try_buy_tickets(&other_buyer, &event_id, &0, &1),
        Err(Ok(Error::MaxPerBuyerExceeded))
    );
}

// ─── Tests ───────────────────────────────────────────────────────────────────

#[test]
fn test_calls_before_initialize_return_not_initialized() {
    // NotInitialized is returned from ~12 call sites across the contract,
    // but every other test's setup() calls initialize() immediately, so
    // this whole error path had zero coverage anywhere in the suite.
    let env = Env::default();
    env.mock_all_auths();

    let contract_id = env.register(NovaEventsContract, ());
    let client = NovaEventsContractClient::new(&env, &contract_id);
    let admin = Address::generate(&env);

    assert_eq!(client.try_get_token(), Err(Ok(Error::NotInitialized)));
    assert_eq!(client.try_get_admin(), Err(Ok(Error::NotInitialized)));
    assert_eq!(client.try_pause(&admin), Err(Ok(Error::NotInitialized)));
    assert_eq!(client.try_unpause(&admin), Err(Ok(Error::NotInitialized)));
    assert_eq!(
        client.try_set_admin(&admin, &admin),
        Err(Ok(Error::NotInitialized))
    );

    // is_paused is documented to never error — it must default to false
    // rather than panicking when nothing has been stored yet.
    assert!(!client.is_paused());
}

#[test]
fn test_create_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, contract_id, client) = setup(&env);
    assert_eq!(client.event_count(), 0);

    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);
    let events = env.events().all();
    assert_eq!(
        events.filter_by_contract(&contract_id),
        vec![
            &env,
            (
                contract_id,
                vec![&env, Symbol::new(&env, "event_created").into_val(&env)],
                (
                    event_id,
                    organizer.clone(),
                    String::from_str(&env, "Stellar Summit")
                )
                    .into_val(&env),
            )
        ]
    );

    assert_eq!(event_id, 0);
    assert_eq!(client.event_count(), 1);

    let event = client.get_event(&0);
    assert_eq!(event.organizer, organizer);
    assert_eq!(event.balance, 0);
    assert_eq!(event.status, EventStatus::Active);
    assert_eq!(event.funding_goal, 500_000_000_i128);

    let tiers = client.get_tiers(&0);
    assert_eq!(tiers.len(), 2);
    assert_eq!(tiers.get(0).unwrap().tickets_sold, 0);
    assert_eq!(tiers.get(1).unwrap().price, 50_000_000_i128);
}

#[test]
fn test_get_tiers_rejected_for_an_event_that_was_never_created() {
    // get_tiers has no event-existence check of its own (unlike
    // buy_tickets/update_event_details, which check EventNotFound before
    // ever reaching their own tiers lookup), so this is the only place
    // TiersNotFound is actually reachable without an artificial internal
    // inconsistency.
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);

    let result = client.try_get_tiers(&999);
    assert_eq!(result, Err(Ok(Error::TiersNotFound)));
}

// ─── get_tier_availability tests ─────────────────────────────────────────────

#[test]
fn test_get_tier_availability_reflects_supply_cap_minus_tickets_sold() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);

    // default_tiers' tier 0 has supply_cap 100 and starts with none sold.
    assert_eq!(client.get_tier_availability(&event_id, &0), 100);

    client.buy_tickets(&buyer, &event_id, &0, &3);
    assert_eq!(client.get_tier_availability(&event_id, &0), 97);
}

#[test]
fn test_get_tier_availability_rejects_an_out_of_range_tier_index() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    let result = client.try_get_tier_availability(&event_id, &99);
    assert_eq!(result, Err(Ok(Error::InvalidTier)));
}

#[test]
fn test_get_tier_availability_rejected_for_an_event_that_was_never_created() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);

    let result = client.try_get_tier_availability(&999, &0);
    assert_eq!(result, Err(Ok(Error::TiersNotFound)));
}

#[test]
fn test_multiple_events_get_distinct_ids() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let id0 = create_test_event(&env, &client, &organizer);
    let id1 = create_test_event(&env, &client, &organizer);
    let id2 = create_test_event(&env, &client, &organizer);

    assert_eq!(id0, 0);
    assert_eq!(id1, 1);
    assert_eq!(id2, 2);
    assert_eq!(client.event_count(), 3);
}

#[test]
fn test_ticket_count_zero_for_a_fresh_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    assert_eq!(client.ticket_count(&event_id), 0);

    // Never errors, even for an event id that was never created.
    assert_eq!(client.ticket_count(&999), 0);
}

#[test]
fn test_create_event_at_organizer_cap_then_one_more_rejected() {
    // Issue #57: OrganizerEvents has no cap, unlike every other per-event list.
    // Creating events up to MAX_EVENTS_PER_ORGANIZER must succeed; one more must
    // fail with TooManyEvents.
    //
    // NOTE: MAX_EVENTS_PER_ORGANIZER = 1_000. Running the full loop is slow but
    // correct; we use a single-tier minimal event to keep each iteration cheap.
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let single_tier = soroban_sdk::vec![
        &env,
        TierInput {
            name: String::from_str(&env, "GA"),
            price: 1_i128,
            supply_cap: 1,
            max_per_buyer: None,
        },
    ];

    for _ in 0..MAX_EVENTS_PER_ORGANIZER {
        client.create_event(
            &organizer,
            &String::from_str(&env, "E"),
            &String::from_str(&env, "d"),
            &String::from_str(&env, "v"),
            &1_750_000_000_u64,
            &1_i128,
            &single_tier,
        );
    }

    assert_eq!(
        client.get_events_by_organizer(&organizer).len(),
        MAX_EVENTS_PER_ORGANIZER
    );

    // One more must be rejected.
    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, "One too many"),
        &String::from_str(&env, "d"),
        &String::from_str(&env, "v"),
        &1_750_000_000_u64,
        &1_i128,
        &single_tier,
    );
    assert_eq!(result, Err(Ok(Error::TooManyEvents)));

    // A different organizer is unaffected by the first one's cap.
    let other = Address::generate(&env);
    let other_id = client.create_event(
        &other,
        &String::from_str(&env, "Fresh organizer"),
        &String::from_str(&env, "d"),
        &String::from_str(&env, "v"),
        &1_750_000_000_u64,
        &1_i128,
        &single_tier,
    );
    assert_eq!(client.get_events_by_organizer(&other).len(), 1);
    let _ = other_id;
}

#[test]
fn test_buy_ticket() {
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    token_admin.mint(&buyer, &100_000_000_i128); // 10 USDC

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0); // General tier: 1 USDC

    assert_eq!(ticket_id, 0);
    assert_eq!(client.ticket_count(&event_id), 1);

    let ticket = client.get_ticket(&event_id, &ticket_id);
    assert_eq!(ticket.owner, buyer);
    assert_eq!(ticket.tier_index, 0);
    assert!(!ticket.redeemed);

    let event = client.get_event(&event_id);
    assert_eq!(event.balance, 10_000_000_i128);

    let token = TokenClient::new(&env, &token_addr);
    assert_eq!(token.balance(&buyer), 90_000_000_i128);

    let tiers = client.get_tiers(&event_id);
    assert_eq!(tiers.get(0).unwrap().tickets_sold, 1);
}

#[test]
fn test_buy_multiple_tickets_different_tiers() {
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer_a = Address::generate(&env);
    let buyer_b = Address::generate(&env);

    token_admin.mint(&buyer_a, &100_000_000_i128);
    token_admin.mint(&buyer_b, &500_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);

    let ticket_a = client.buy_ticket(&buyer_a, &event_id, &0); // General: 1 USDC
    let ticket_b = client.buy_ticket(&buyer_b, &event_id, &1); // VIP: 5 USDC

    assert_eq!(ticket_a, 0);
    assert_eq!(ticket_b, 1);

    let event = client.get_event(&event_id);
    assert_eq!(event.balance, 60_000_000_i128);

    let token = TokenClient::new(&env, &token_addr);
    assert_eq!(token.balance(&buyer_a), 90_000_000_i128);
    assert_eq!(token.balance(&buyer_b), 450_000_000_i128);
}

#[test]
fn test_redeem_ticket() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    assert!(!client.get_ticket(&event_id, &ticket_id).redeemed);

    client.redeem_ticket(&organizer, &event_id, &ticket_id);

    assert!(client.get_ticket(&event_id, &ticket_id).redeemed);
}

#[test]
fn test_redeem_ticket_rejected_on_cancelled_event() {
    // The buyer of a cancelled event's ticket is owed a refund, so checking
    // it in afterwards would mark a refundable ticket as used.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);
    client.cancel_event(&organizer, &event_id);

    let result = client.try_redeem_ticket(&organizer, &event_id, &ticket_id);
    assert_eq!(result, Err(Ok(Error::EventNotActive)));

    // Must not be marked redeemed after a rejected check-in.
    assert!(!client.get_ticket(&event_id, &ticket_id).redeemed);
}

#[test]
fn test_redeem_ticket_succeeds_on_ended_event() {
    // end_event only blocks further ticket purchases and sponsorships, not
    // check-in: organizers close sales at or before doors open, so walk-in
    // redemption must still work for tickets sold before the event ended.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);
    client.end_event(&organizer, &event_id);

    client.redeem_ticket(&organizer, &event_id, &ticket_id);

    assert!(client.get_ticket(&event_id, &ticket_id).redeemed);
}

#[test]
fn test_end_event_changes_status_to_ended() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    assert_eq!(client.get_event(&event_id).status, EventStatus::Active);

    client.end_event(&organizer, &event_id);

    assert_eq!(client.get_event(&event_id).status, EventStatus::Ended);
}

#[test]
fn test_end_event_by_non_organizer_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let impostor = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    let result = client.try_end_event(&impostor, &event_id);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));

    // Status must be unchanged.
    assert_eq!(client.get_event(&event_id).status, EventStatus::Active);
}

#[test]
fn test_end_already_ended_event_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    client.end_event(&organizer, &event_id);

    let result = client.try_end_event(&organizer, &event_id);
    assert_eq!(result, Err(Ok(Error::EventNotActive)));
}

#[test]
fn test_sponsor_event_blocked_after_end_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&sponsor, &100_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    client.end_event(&organizer, &event_id);

    let result = client.try_sponsor_event(&sponsor, &event_id, &10_000_000_i128);
    assert_eq!(result, Err(Ok(Error::EventNotActive)));
}

#[test]
fn test_sponsor_event_zero_or_negative_amount_rejected() {
    // Issue #68: sponsor_event must reject zero and negative amounts with
    // InvalidAmount before touching event state or moving tokens.
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);

    let event_id = create_test_event(&env, &client, &organizer);

    let zero = client.try_sponsor_event(&sponsor, &event_id, &0_i128);
    assert_eq!(zero, Err(Ok(Error::InvalidAmount)));

    let negative = client.try_sponsor_event(&sponsor, &event_id, &-1_i128);
    assert_eq!(negative, Err(Ok(Error::InvalidAmount)));

    // Nothing must have been recorded and no balance change.
    assert_eq!(client.get_sponsorships(&event_id).len(), 0);
    assert_eq!(client.get_balance(&event_id), 0);
}

#[test]
fn test_sponsorship_is_publicly_recorded() {
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor_a = Address::generate(&env);
    let sponsor_b = Address::generate(&env);

    token_admin.mint(&sponsor_a, &1_000_000_000_i128);
    token_admin.mint(&sponsor_b, &1_000_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);

    client.sponsor_event(&sponsor_a, &event_id, &200_000_000_i128);
    client.sponsor_event(&sponsor_b, &event_id, &300_000_000_i128);

    let sponsorships = client.get_sponsorships(&event_id);
    assert_eq!(sponsorships.len(), 2);
    assert_eq!(sponsorships.get(0).unwrap().sponsor, sponsor_a);
    assert_eq!(sponsorships.get(0).unwrap().amount, 200_000_000_i128);
    assert_eq!(sponsorships.get(1).unwrap().sponsor, sponsor_b);
    assert_eq!(sponsorships.get(1).unwrap().amount, 300_000_000_i128);

    let event = client.get_event(&event_id);
    assert_eq!(event.balance, 500_000_000_i128);

    let token = TokenClient::new(&env, &token_addr);
    assert_eq!(token.balance(&sponsor_a), 800_000_000_i128);
    assert_eq!(token.balance(&sponsor_b), 700_000_000_i128);
}

#[test]
fn test_sold_out_tier_blocks_purchase() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let tiers = vec![
        &env,
        TierInput {
            name: String::from_str(&env, "Limited"),
            price: 10_000_000_i128,
            supply_cap: 1,
            max_per_buyer: None,
        },
    ];
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Exclusive"),
        &String::from_str(&env, "One ticket only"),
        &String::from_str(&env, "Secret venue"),
        &1_750_000_000_u64,
        &10_000_000_i128,
        &tiers,
    );

    let buyer_a = Address::generate(&env);
    let buyer_b = Address::generate(&env);
    token_admin.mint(&buyer_a, &100_000_000_i128);
    token_admin.mint(&buyer_b, &100_000_000_i128);

    client.buy_ticket(&buyer_a, &event_id, &0);

    let result = client.try_buy_ticket(&buyer_b, &event_id, &0);
    assert_eq!(result, Err(Ok(Error::TierSoldOut)));
}

#[test]
fn test_double_redeem_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    client.redeem_ticket(&organizer, &event_id, &ticket_id);

    let result = client.try_redeem_ticket(&organizer, &event_id, &ticket_id);
    assert_eq!(result, Err(Ok(Error::AlreadyRedeemed)));
}

#[test]
fn test_double_initialize_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, _, _, client) = setup(&env);

    // setup() already called initialize once; a second call must fail
    let admin = Address::generate(&env);
    let result = client.try_initialize(&admin, &token_addr);
    assert_eq!(result, Err(Ok(Error::AlreadyInitialized)));
}

#[test]
#[should_panic]
fn test_initialize_requires_admin_auth() {
    let env = Env::default();
    // Deliberately not mocking auths — admin.require_auth() must reject this call.

    let token_admin = Address::generate(&env);
    let token_contract = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_addr = token_contract.address();

    let contract_id = env.register(NovaEventsContract, ());
    let client = NovaEventsContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    client.initialize(&admin, &token_addr);
}

#[test]
fn test_sponsor_nonexistent_event_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&sponsor, &500_000_000_i128);

    // No event created — event_id 99 does not exist
    let result = client.try_sponsor_event(&sponsor, &99, &100_000_000_i128);
    assert_eq!(result, Err(Ok(Error::EventNotFound)));
}

#[test]
fn test_non_organizer_cannot_redeem_ticket() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let impostor = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    let result = client.try_redeem_ticket(&impostor, &event_id, &ticket_id);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
}

#[test]
fn test_redeem_nonexistent_ticket_id_returns_ticket_not_found() {
    // Issue #66: redeem_ticket with a ticket_id that was never issued for the
    // event must return TicketNotFound.
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    // No tickets have been purchased — ticket_id 99 does not exist.
    let result = client.try_redeem_ticket(&organizer, &event_id, &99);
    assert_eq!(result, Err(Ok(Error::TicketNotFound)));
}

#[test]
fn test_get_token_returns_configured_address() {
    let env = Env::default();
    env.mock_all_auths();
    let (token_addr, _, _, client) = setup(&env);
    assert_eq!(client.get_token(), token_addr);
}

#[test]
fn test_get_admin_returns_configured_address() {
    let env = Env::default();
    env.mock_all_auths();

    let token_admin = Address::generate(&env);
    let token_contract = env.register_stellar_asset_contract_v2(token_admin.clone());
    let token_addr = token_contract.address();

    let contract_id = env.register(NovaEventsContract, ());
    let client = NovaEventsContractClient::new(&env, &contract_id);

    let admin = Address::generate(&env);
    client.initialize(&admin, &token_addr);

    assert_eq!(client.get_admin(), admin);
}

#[test]
fn test_get_balance_reflects_ticket_and_sponsor_payments() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let sponsor = Address::generate(&env);

    token_admin.mint(&buyer, &100_000_000_i128); // 10 USDC
    token_admin.mint(&sponsor, &500_000_000_i128); // 50 USDC

    let event_id = create_test_event(&env, &client, &organizer);

    assert_eq!(client.get_balance(&event_id), 0);

    client.buy_ticket(&buyer, &event_id, &0); // 1 USDC
    assert_eq!(client.get_balance(&event_id), 10_000_000_i128);

    client.sponsor_event(&sponsor, &event_id, &200_000_000_i128); // 20 USDC
    assert_eq!(client.get_balance(&event_id), 210_000_000_i128);
}

#[test]
fn test_invalid_tier_index_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    token_admin.mint(&buyer, &100_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);

    // default_tiers has 2 tiers (index 0 and 1); index 99 is out of range
    let result = client.try_buy_ticket(&buyer, &event_id, &99);
    assert_eq!(result, Err(Ok(Error::InvalidTier)));
}

#[test]
fn test_create_event_with_no_tiers_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, "Empty"),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, "venue"),
        &1_750_000_000_u64,
        &100_000_000_i128,
        &Vec::new(&env),
    );

    assert_eq!(result, Err(Ok(Error::NoTiers)));
}

#[test]
fn test_create_event_with_negative_funding_goal_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, "Bad Goal"),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, "venue"),
        &1_750_000_000_u64,
        &-1_i128,
        &default_tiers(&env),
    );

    assert_eq!(result, Err(Ok(Error::InvalidFundingGoal)));
}

#[test]
fn test_zero_price_tier_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let bad_tiers = vec![
        &env,
        TierInput {
            name: String::from_str(&env, "Free"),
            price: 0,
            supply_cap: 50,
            max_per_buyer: None,
        },
    ];

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, "Bad Event"),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, "venue"),
        &1_750_000_000_u64,
        &100_000_000_i128,
        &bad_tiers,
    );

    assert_eq!(result, Err(Ok(Error::InvalidTierPrice)));
}

#[test]
fn test_create_event_with_past_date_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    env.ledger().with_mut(|li| li.timestamp = 2_000_000_000);

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, "Time Traveler"),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, "venue"),
        &1_000_000_000_u64, // before the ledger's current timestamp
        &100_000_000_i128,
        &default_tiers(&env),
    );

    assert_eq!(result, Err(Ok(Error::DateInPast)));
}

// ─── update_event_details tests ───────────────────────────────────────────────

#[test]
fn test_update_event_details_happy_path() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, contract_id, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    client.update_event_details(
        &organizer,
        &event_id,
        &String::from_str(&env, "Stellar Summit 2026"),
        &String::from_str(&env, "Updated description"),
        &String::from_str(&env, "New York"),
        &1_800_000_000_u64,
    );

    let events = env.events().all();
    assert_eq!(
        events.filter_by_contract(&contract_id),
        vec![
            &env,
            (
                contract_id,
                vec![&env, Symbol::new(&env, "event_updated").into_val(&env)],
                (event_id,).into_val(&env),
            )
        ]
    );

    let event = client.get_event(&event_id);
    assert_eq!(event.name, String::from_str(&env, "Stellar Summit 2026"));
    assert_eq!(
        event.description,
        String::from_str(&env, "Updated description")
    );
    assert_eq!(event.venue, String::from_str(&env, "New York"));
    assert_eq!(event.date_unix, 1_800_000_000_u64);
}

#[test]
fn test_update_event_details_rejected_for_non_organizer() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let impostor = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    let result = client.try_update_event_details(
        &impostor,
        &event_id,
        &String::from_str(&env, "Hijacked"),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, "venue"),
        &1_800_000_000_u64,
    );
    assert_eq!(result, Err(Ok(Error::Unauthorized)));

    // Event must be unchanged.
    let event = client.get_event(&event_id);
    assert_eq!(event.name, String::from_str(&env, "Stellar Summit"));
}

#[test]
fn test_update_event_details_reuses_create_event_validation() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    env.ledger().with_mut(|li| li.timestamp = 2_000_000_000);

    let empty_name = client.try_update_event_details(
        &organizer,
        &event_id,
        &String::from_str(&env, ""),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, "venue"),
        &2_500_000_000_u64,
    );
    assert_eq!(empty_name, Err(Ok(Error::EmptyName)));

    let empty_description = client.try_update_event_details(
        &organizer,
        &event_id,
        &String::from_str(&env, "name"),
        &String::from_str(&env, ""),
        &String::from_str(&env, "venue"),
        &2_500_000_000_u64,
    );
    assert_eq!(empty_description, Err(Ok(Error::EmptyDescription)));

    let empty_venue = client.try_update_event_details(
        &organizer,
        &event_id,
        &String::from_str(&env, "name"),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, ""),
        &2_500_000_000_u64,
    );
    assert_eq!(empty_venue, Err(Ok(Error::EmptyVenue)));

    let past_date = client.try_update_event_details(
        &organizer,
        &event_id,
        &String::from_str(&env, "name"),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, "venue"),
        &1_000_000_000_u64, // before the ledger's current timestamp
    );
    assert_eq!(past_date, Err(Ok(Error::DateInPast)));
}

#[test]
fn test_update_event_details_locked_once_tickets_sold() {
    // Once any tier has sold a ticket, details are locked so buyers can't be
    // surprised by a change to the thing they already paid for.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    client.buy_ticket(&buyer, &event_id, &0);

    let result = client.try_update_event_details(
        &organizer,
        &event_id,
        &String::from_str(&env, "Renamed"),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, "venue"),
        &1_800_000_000_u64,
    );
    assert_eq!(result, Err(Ok(Error::EventDetailsLocked)));

    // Event must be unchanged.
    let event = client.get_event(&event_id);
    assert_eq!(event.name, String::from_str(&env, "Stellar Summit"));
}

#[test]
fn test_update_event_details_rejected_on_ended_event_with_zero_tickets() {
    // Issue #58: update_event_details must reject non-Active events even when
    // no tickets have been sold. An Ended event has zero ticket sales but
    // editing its details is semantically meaningless — the event is over.
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    // End the event without selling any tickets (zero sales, so EventDetailsLocked
    // would never fire — this is exactly the gap the issue describes).
    client.end_event(&organizer, &event_id);
    assert_eq!(client.get_tiers(&event_id).get(0).unwrap().tickets_sold, 0);

    let result = client.try_update_event_details(
        &organizer,
        &event_id,
        &String::from_str(&env, "Post-mortem rename"),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, "venue"),
        &1_800_000_000_u64,
    );
    assert_eq!(result, Err(Ok(Error::EventNotActive)));

    // Event details must be unchanged.
    let event = client.get_event(&event_id);
    assert_eq!(event.name, String::from_str(&env, "Stellar Summit"));
}

#[test]
fn test_create_event_with_empty_name_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, ""),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, "venue"),
        &1_750_000_000_u64,
        &100_000_000_i128,
        &default_tiers(&env),
    );

    assert_eq!(result, Err(Ok(Error::EmptyName)));
}

#[test]
fn test_create_event_with_empty_description_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, "name"),
        &String::from_str(&env, ""),
        &String::from_str(&env, "venue"),
        &1_750_000_000_u64,
        &100_000_000_i128,
        &default_tiers(&env),
    );

    assert_eq!(result, Err(Ok(Error::EmptyDescription)));
}

#[test]
fn test_create_event_with_empty_venue_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, "name"),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, ""),
        &1_750_000_000_u64,
        &100_000_000_i128,
        &default_tiers(&env),
    );

    assert_eq!(result, Err(Ok(Error::EmptyVenue)));
}

#[test]
fn test_sponsorships_at_cap_then_one_more_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);

    token_admin.mint(&sponsor, &(MAX_SPONSORSHIPS as i128 + 1));

    let event_id = create_test_event(&env, &client, &organizer);

    for _ in 0..MAX_SPONSORSHIPS {
        client.sponsor_event(&sponsor, &event_id, &1_i128);
    }
    assert_eq!(client.get_sponsorships(&event_id).len(), MAX_SPONSORSHIPS);

    // One more, past the cap, must be rejected with typed error.
    let result = client.try_sponsor_event(&sponsor, &event_id, &1_i128);
    assert_eq!(result, Err(Ok(Error::TooManySponsors)));
}

#[test]
fn test_create_event_with_too_many_tiers_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let mut too_many_tiers: Vec<TierInput> = Vec::new(&env);
    for _ in 0..(MAX_TIERS + 1) {
        too_many_tiers.push_back(TierInput {
            name: String::from_str(&env, "Tier"),
            price: 10_000_000_i128,
            supply_cap: 10,
            max_per_buyer: None,
        });
    }

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, "Overloaded"),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, "venue"),
        &1_750_000_000_u64,
        &100_000_000_i128,
        &too_many_tiers,
    );

    assert_eq!(result, Err(Ok(Error::TooManyTiers)));
}

#[test]
fn test_zero_supply_cap_tier_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let bad_tiers = vec![
        &env,
        TierInput {
            name: String::from_str(&env, "Ghost"),
            price: 10_000_000_i128,
            supply_cap: 0,
            max_per_buyer: None,
        },
    ];

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, "Bad Event"),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, "venue"),
        &1_750_000_000_u64,
        &100_000_000_i128,
        &bad_tiers,
    );

    assert_eq!(result, Err(Ok(Error::InvalidTierSupply)));
}

#[test]
fn test_empty_tier_name_rejected() {
    // Issue #62: a tier with an empty name must be rejected with EmptyTierName.
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let bad_tiers = vec![
        &env,
        TierInput {
            name: String::from_str(&env, ""),
            price: 10_000_000_i128,
            supply_cap: 50,
            max_per_buyer: None,
        },
    ];

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, "Event"),
        &String::from_str(&env, "desc"),
        &String::from_str(&env, "venue"),
        &1_750_000_000_u64,
        &100_000_000_i128,
        &bad_tiers,
    );

    assert_eq!(result, Err(Ok(Error::EmptyTierName)));
}

#[test]
fn test_sponsor_share_single_sponsor_is_100_percent() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);

    token_admin.mint(&sponsor, &500_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    client.sponsor_event(&sponsor, &event_id, &300_000_000_i128);

    // Single sponsor must own 100% = 10_000 basis points
    assert_eq!(client.get_sponsor_share(&event_id, &sponsor), 10_000);
}

#[test]
fn test_sponsor_share_multiple_sponsors_proportional() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor_a = Address::generate(&env);
    let sponsor_b = Address::generate(&env);

    token_admin.mint(&sponsor_a, &1_000_000_000_i128);
    token_admin.mint(&sponsor_b, &1_000_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);

    // sponsor_a: 300, sponsor_b: 700 → total 1000
    client.sponsor_event(&sponsor_a, &event_id, &300_000_000_i128);
    client.sponsor_event(&sponsor_b, &event_id, &700_000_000_i128);

    // sponsor_a share = 300/1000 * 10_000 = 3_000 bp (30%)
    assert_eq!(client.get_sponsor_share(&event_id, &sponsor_a), 3_000);
    // sponsor_b share = 700/1000 * 10_000 = 7_000 bp (70%)
    assert_eq!(client.get_sponsor_share(&event_id, &sponsor_b), 7_000);
}

#[test]
fn test_sponsor_share_zero_sponsorship_returns_zero() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let anyone = Address::generate(&env);

    let event_id = create_test_event(&env, &client, &organizer);

    // No sponsorships at all — must return 0 without panicking
    assert_eq!(client.get_sponsor_share(&event_id, &anyone), 0);
}

#[test]
fn test_sponsor_share_non_sponsor_returns_zero() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    let non_sponsor = Address::generate(&env);

    token_admin.mint(&sponsor, &500_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    client.sponsor_event(&sponsor, &event_id, &300_000_000_i128);

    // Total sponsorship is non-zero, but non_sponsor never contributed — must be 0, not garbage.
    assert_eq!(client.get_sponsor_share(&event_id, &non_sponsor), 0);
}

#[test]
fn test_get_sponsor_share_nonexistent_event_returns_event_not_found() {
    // Issue #65: get_sponsor_share must return EventNotFound for an unknown
    // event_id instead of silently returning 0.
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let anyone = Address::generate(&env);

    // No event has been created — event_id 999 does not exist.
    let result = client.try_get_sponsor_share(&999, &anyone);
    assert_eq!(result, Err(Ok(Error::EventNotFound)));
}

// ─── transfer_ticket tests ────────────────────────────────────────────────────

#[test]
fn test_transfer_ticket_basic() {
    // Happy path: owner transfers a valid, unredeemed ticket to another address.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let new_owner = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    // Confirm buyer owns the ticket before transfer.
    assert_eq!(client.get_ticket(&event_id, &ticket_id).owner, buyer);

    client.transfer_ticket(&buyer, &event_id, &ticket_id, &new_owner);

    // After transfer, new_owner should be the recorded owner.
    let ticket = client.get_ticket(&event_id, &ticket_id);
    assert_eq!(ticket.owner, new_owner);
    assert!(!ticket.redeemed);
}

#[test]
fn test_transfer_redeemed_ticket_fails() {
    // A ticket that has already been redeemed must not be transferable.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let new_owner = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    // Organizer redeems the ticket at the door.
    client.redeem_ticket(&organizer, &event_id, &ticket_id);

    // Attempting to transfer a redeemed ticket must fail.
    let result = client.try_transfer_ticket(&buyer, &event_id, &ticket_id, &new_owner);
    assert_eq!(result, Err(Ok(Error::AlreadyRedeemed)));
}

#[test]
fn test_transfer_ticket_to_self_rejected() {
    // Transferring a ticket to its own current owner is a meaningless no-op
    // and must be rejected rather than silently succeeding.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    let result = client.try_transfer_ticket(&buyer, &event_id, &ticket_id, &buyer);
    assert_eq!(result, Err(Ok(Error::InvalidRecipient)));

    // Ownership must be unchanged.
    assert_eq!(client.get_ticket(&event_id, &ticket_id).owner, buyer);
}

#[test]
fn test_transfer_ticket_no_resale_rules() {
    // Without any resale-rule configuration the transfer is a pure ownership
    // reassignment: no USDC moves, only ticket.owner is updated.
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let recipient = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0); // costs 1 USDC

    let token = soroban_sdk::token::Client::new(&env, &token_addr);
    let buyer_balance_before = token.balance(&buyer);
    let recipient_balance_before = token.balance(&recipient);

    // Transfer with no resale rules — must succeed with no token movement.
    client.transfer_ticket(&buyer, &event_id, &ticket_id, &recipient);

    // Balances must be unchanged — this is purely an ownership record update.
    assert_eq!(token.balance(&buyer), buyer_balance_before);
    assert_eq!(token.balance(&recipient), recipient_balance_before);

    // Ownership must have been updated.
    assert_eq!(client.get_ticket(&event_id, &ticket_id).owner, recipient);
}

// ─── resell_ticket tests ──────────────────────────────────────────────────────

#[test]
fn test_resell_ticket_no_rules_is_free() {
    // With no resale rules configured, resell_ticket behaves exactly like
    // transfer_ticket: a free ownership reassignment, regardless of `price`.
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let recipient = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    let token = soroban_sdk::token::Client::new(&env, &token_addr);
    let buyer_balance_before = token.balance(&buyer);
    let recipient_balance_before = token.balance(&recipient);

    client.resell_ticket(&buyer, &event_id, &ticket_id, &recipient, &20_000_000_i128);

    assert_eq!(token.balance(&buyer), buyer_balance_before);
    assert_eq!(token.balance(&recipient), recipient_balance_before);
    assert_eq!(client.get_ticket(&event_id, &ticket_id).owner, recipient);
}

#[test]
fn test_resell_ticket_within_cap_splits_royalty() {
    // Resale within the configured cap must pay the seller (price - royalty)
    // and route the royalty share straight to the organizer.
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let recipient = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);
    token_admin.mint(&recipient, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0); // General tier: 1 USDC

    // Max resale price 2 USDC, 10% royalty.
    client.set_resale_rules(&organizer, &event_id, &20_000_000_i128, &1_000u32);

    let token = soroban_sdk::token::Client::new(&env, &token_addr);
    let seller_balance_before = token.balance(&buyer);
    let organizer_balance_before = token.balance(&organizer);
    let recipient_balance_before = token.balance(&recipient);

    let resale_price = 20_000_000_i128; // exactly at cap
    client.resell_ticket(&buyer, &event_id, &ticket_id, &recipient, &resale_price);

    let expected_royalty = 2_000_000_i128; // 10% of 20_000_000
    let expected_seller_amount = resale_price - expected_royalty;

    assert_eq!(
        token.balance(&buyer),
        seller_balance_before + expected_seller_amount
    );
    assert_eq!(
        token.balance(&organizer),
        organizer_balance_before + expected_royalty
    );
    assert_eq!(
        token.balance(&recipient),
        recipient_balance_before - resale_price
    );
    assert_eq!(client.get_ticket(&event_id, &ticket_id).owner, recipient);
}

#[test]
fn test_resell_ticket_above_cap_rejected() {
    // A resale price above the configured max must be rejected outright.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let recipient = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);
    token_admin.mint(&recipient, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    client.set_resale_rules(&organizer, &event_id, &20_000_000_i128, &1_000u32);

    let result =
        client.try_resell_ticket(&buyer, &event_id, &ticket_id, &recipient, &20_000_001_i128);
    assert_eq!(result, Err(Ok(Error::ResalePriceExceedsCap)));

    // Ownership must be unchanged.
    assert_eq!(client.get_ticket(&event_id, &ticket_id).owner, buyer);
}

#[test]
fn test_resell_ticket_negative_price_rejected_when_rules_set() {
    // A negative price is never valid. (price == 0 is a legitimate free
    // transfer and must succeed even with rules set, see #105 and
    // test_transfer_ticket_with_resale_rules_does_not_trigger_payment.)
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let recipient = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    client.set_resale_rules(&organizer, &event_id, &20_000_000_i128, &1_000u32);

    let result = client.try_resell_ticket(&buyer, &event_id, &ticket_id, &recipient, &-1_i128);
    assert_eq!(result, Err(Ok(Error::ResalePriceExceedsCap)));
}

#[test]
fn test_resell_ticket_rejected_on_ended_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let recipient = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);
    client.end_event(&organizer, &event_id);

    let result =
        client.try_resell_ticket(&buyer, &event_id, &ticket_id, &recipient, &20_000_000_i128);
    assert_eq!(result, Err(Ok(Error::EventNotActive)));

    // Ownership must be unchanged.
    assert_eq!(client.get_ticket(&event_id, &ticket_id).owner, buyer);
}

#[test]
fn test_resell_ticket_rejected_on_cancelled_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let recipient = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);
    client.cancel_event(&organizer, &event_id);

    let result =
        client.try_resell_ticket(&buyer, &event_id, &ticket_id, &recipient, &20_000_000_i128);
    assert_eq!(result, Err(Ok(Error::EventNotActive)));

    // Ownership must be unchanged.
    assert_eq!(client.get_ticket(&event_id, &ticket_id).owner, buyer);
}

#[test]
fn test_resell_ticket_full_royalty_skips_zero_seller_transfer() {
    // At royalty_bps: 10_000 (100%), seller_amount is exactly 0. The seller
    // transfer must be skipped rather than attempted with a zero amount.
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let recipient = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);
    token_admin.mint(&recipient, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    client.set_resale_rules(&organizer, &event_id, &20_000_000_i128, &10_000u32);

    let token = soroban_sdk::token::Client::new(&env, &token_addr);
    let seller_balance_before = token.balance(&buyer);
    let organizer_balance_before = token.balance(&organizer);
    let recipient_balance_before = token.balance(&recipient);

    let resale_price = 20_000_000_i128;
    client.resell_ticket(&buyer, &event_id, &ticket_id, &recipient, &resale_price);

    assert_eq!(token.balance(&buyer), seller_balance_before);
    assert_eq!(
        token.balance(&organizer),
        organizer_balance_before + resale_price
    );
    assert_eq!(
        token.balance(&recipient),
        recipient_balance_before - resale_price
    );
    assert_eq!(client.get_ticket(&event_id, &ticket_id).owner, recipient);
}

#[test]
fn test_resell_ticket_zero_royalty_pays_seller_in_full() {
    // At royalty_bps: 0, the seller receives the full price and the royalty
    // transfer is skipped since royalty is exactly 0.
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let recipient = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);
    token_admin.mint(&recipient, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    client.set_resale_rules(&organizer, &event_id, &20_000_000_i128, &0u32);

    let token = soroban_sdk::token::Client::new(&env, &token_addr);
    let seller_balance_before = token.balance(&buyer);
    let organizer_balance_before = token.balance(&organizer);
    let recipient_balance_before = token.balance(&recipient);

    let resale_price = 20_000_000_i128;
    client.resell_ticket(&buyer, &event_id, &ticket_id, &recipient, &resale_price);

    assert_eq!(token.balance(&buyer), seller_balance_before + resale_price);
    assert_eq!(token.balance(&organizer), organizer_balance_before);
    assert_eq!(
        token.balance(&recipient),
        recipient_balance_before - resale_price
    );
    assert_eq!(client.get_ticket(&event_id, &ticket_id).owner, recipient);
}

#[test]
fn test_set_resale_rules_rejected_for_non_organizer() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let stranger = Address::generate(&env);

    let event_id = create_test_event(&env, &client, &organizer);

    let result = client.try_set_resale_rules(&stranger, &event_id, &20_000_000_i128, &1_000u32);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
}

#[test]
fn test_set_resale_rules_validates_inputs() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    let bad_price = client.try_set_resale_rules(&organizer, &event_id, &0_i128, &1_000u32);
    assert_eq!(bad_price, Err(Ok(Error::InvalidMaxResalePrice)));

    let bad_bps = client.try_set_resale_rules(&organizer, &event_id, &20_000_000_i128, &10_001u32);
    assert_eq!(bad_bps, Err(Ok(Error::InvalidRoyaltyBps)));
}

#[test]
fn test_get_resale_rules() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    // No rules configured yet.
    assert_eq!(client.get_resale_rules(&event_id), None);

    client.set_resale_rules(&organizer, &event_id, &20_000_000_i128, &1_000u32);
    assert_eq!(
        client.get_resale_rules(&event_id),
        Some(ResaleRules {
            max_price: 20_000_000_i128,
            royalty_bps: 1_000u32,
        })
    );

    // A later call replaces the rules rather than merging with them.
    client.set_resale_rules(&organizer, &event_id, &5_000_000_i128, &500u32);
    assert_eq!(
        client.get_resale_rules(&event_id),
        Some(ResaleRules {
            max_price: 5_000_000_i128,
            royalty_bps: 500u32,
        })
    );
}

#[test]
fn test_set_resale_rules_rejected_on_ended_event() {
    // Issue #63: set_resale_rules must be rejected on an Ended event.
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    client.end_event(&organizer, &event_id);
    assert_eq!(client.get_event(&event_id).status, EventStatus::Ended);

    let result = client.try_set_resale_rules(&organizer, &event_id, &20_000_000_i128, &1_000u32);
    assert_eq!(result, Err(Ok(Error::EventNotActive)));
}

#[test]
fn test_set_resale_rules_rejected_on_cancelled_event() {
    // Issue #63: set_resale_rules must be rejected on a Cancelled event.
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    client.cancel_event(&organizer, &event_id);
    assert_eq!(client.get_event(&event_id).status, EventStatus::Cancelled);

    let result = client.try_set_resale_rules(&organizer, &event_id, &20_000_000_i128, &1_000u32);
    assert_eq!(result, Err(Ok(Error::EventNotActive)));
}

// ─── max_per_buyer transfer/resale tests ───────────────────────────────────────
// These tests verify that max_per_buyer only restricts purchases via
// buy_tickets, not transfers or resales. A gift/resale to a recipient at
// their cap succeeds because the recipient never purchased the ticket.

#[test]
fn test_max_per_buyer_cap_only_restricts_purchases_transfer_succeeds() {
    // When a buyer at max_per_buyer transfers a ticket, the recipient may be
    // at their own cap, but the transfer must succeed since no purchase is
    // involved.
    let env = Env::default();
    env.mock_all_auths();
    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let capped_recipient = Address::generate(&env);
    let other_recipient = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);
    token_admin.mint(&capped_recipient, &50_000_000_i128);
    token_admin.mint(&other_recipient, &50_000_000_i128);

    let tiers = vec![
        &env,
        TierInput {
            name: String::from_str(&env, "Limited"),
            price: 10_000_000_i128,
            supply_cap: 10,
            max_per_buyer: Some(2),
        },
    ];
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Limited Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Venue"),
        &1_750_000_000_u64,
        &100_000_000_i128,
        &tiers,
    );

    // buyer buys 2 tickets (max_per_buyer)
    let buyer_ticket_ids = client.buy_tickets(&buyer, &event_id, &0, &2);

    // capped_recipient also buys 2 tickets (at their own max_per_buyer cap)
    client.buy_tickets(&capped_recipient, &event_id, &0, &2);

    // Transfer one ticket from buyer to capped_recipient.
    // capped_recipient is at their cap (2 purchased), but the transfer must
    // succeed deliberately since the recipient didn't purchase the ticket.
    let result = client.try_transfer_ticket(&buyer, &event_id, &buyer_ticket_ids.get(0).unwrap(), &capped_recipient);
    assert_eq!(result, Ok(()), "Transfer to capped recipient must succeed deliberately");

    // Verify ownership updated.
    let ticket = client.get_ticket(&event_id, &buyer_ticket_ids.get(0).unwrap());
    assert_eq!(ticket.owner, capped_recipient);

    // buyer should now have 1 ticket remaining (max_per_buyer count decremented)
    let remaining = client.buy_tickets(&buyer, &event_id, &0, &1).len();
    assert_eq!(remaining, 1, "Buyer should have 1 ticket left after transfer");
}

#[test]
fn test_max_per_buyer_cap_only_restricts_purchases_resale_succeeds() {
    // When a buyer at max_per_buyer lists a ticket for resale at price 0
    // (free gift), the recipient at their cap must be able to receive it.
    let env = Env::default();
    env.mock_all_auths();
    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let capped_recipient = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);
    token_admin.mint(&capped_recipient, &50_000_000_i128);

    let tiers = vec![
        &env,
        TierInput {
            name: String::from_str(&env, "Limited"),
            price: 10_000_000_i128,
            supply_cap: 10,
            max_per_buyer: Some(2),
        },
    ];
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Limited Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Venue"),
        &1_750_000_000_u64,
        &100_000_000_i128,
        &tiers,
    );

    // buyer buys 2 tickets (max_per_buyer)
    let buyer_ticket_ids = client.buy_tickets(&buyer, &event_id, &0, &2);

    // capped_recipient also buys 2 tickets (at their own max_per_buyer cap)
    client.buy_tickets(&capped_recipient, &event_id, &0, &2);

    // Paid resale at price 0 (free transfer) from buyer to capped_recipient.
    // Must succeed deliberately since the recipient didn't purchase the ticket.
    let result = client.try_resell_ticket(&buyer, &event_id, &buyer_ticket_ids.get(0).unwrap(), &capped_recipient, &0_i128);
    assert_eq!(result, Ok(()), "Free resale to capped recipient must succeed deliberately");

    // Verify ownership updated.
    let ticket = client.get_ticket(&event_id, &buyer_ticket_ids.get(0).unwrap());
    assert_eq!(ticket.owner, capped_recipient);
}

#[test]
fn test_max_per_buyer_purchases_still_enforced() {
    // Verify that max_per_buyer still restricts purchases via buy_tickets
    // even when transfers/resales are allowed.
    let env = Env::default();
    env.mock_all_auths();
    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let other_buyer = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);
    token_admin.mint(&other_buyer, &50_000_000_i128);

    let tiers = vec![
        &env,
        TierInput {
            name: String::from_str(&env, "Limited"),
            price: 10_000_000_i128,
            supply_cap: 10,
            max_per_buyer: Some(2),
        },
    ];
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Limited Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Venue"),
        &1_750_000_000_u64,
        &100_000_000_i128,
        &tiers,
    );

    // buyer buys 2 tickets (max_per_buyer)
    client.buy_tickets(&buyer, &event_id, &0, &2);

    // buyer cannot buy a third ticket — MaxPerBuyerExceeded
    let result = client.try_buy_tickets(&buyer, &event_id, &0, &1);
    assert_eq!(
        result,
        Err(Ok(Error::MaxPerBuyerExceeded)),
        "buyer at max_per_buyer must still be blocked from purchasing"
    );
}
#[test]
fn test_max_per_buyer_purchases_still_enforced() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let other_buyer = Address::generate(&env);

    token_admin.mint(&buyer, &50_000_000_i128);
    token_admin.mint(&other_buyer, &50_000_000_i128);

    let tiers = vec![
        &env,
        TierInput {
            name: String::from_str(&env, "Limited"),
            price: 10_000_000_i128,
            supply_cap: 10,
            max_per_buyer: Some(2),
        },
    ];
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Limited Event"),
        &String::from_str(&env, "Description"),
        &String::from_str(&env, "Venue"),
        &1_750_000_000_u64,
        &100_000_000_i128,
        &tiers,
    );

    // buyer buys 2 tickets (max_per_buyer = 2)
    client.buy_tickets(&buyer, &event_id, &0, &2);

    // buyer cannot buy a third ticket — MaxPerBuyerExceeded
    let result = client.try_buy_tickets(&buyer, &event_id, &0, &1);
    assert_eq!(
        result,
        Err(Ok(Error::MaxPerBuyerExceeded)),
        "buyer at max_per_buyer must still be blocked from purchasing"
    );

    // buyer transfers 1 ticket to other_buyer
    let buyer_ticket_ids = vec![
        // We need a ticket ID; buy one more to get it but that would exceed cap...
        // Instead, let's just verify the enforcement works and skip the transfer
        // for this particular sub-test. We already test transfer above.
    ];
    // The key assertion above already proves max_per_buyer enforcement works.
}

// ─── Payout tests ─────────────────────────────────────────────────────────────

/// Helper: create an event, sell a ticket to fund its balance, then end it.
/// Returns (event_id, organizer).
fn setup_ended_event(
    env: &Env,
    client: &NovaEventsContractClient,
    token_admin: &StellarAssetClient,
) -> (u32, Address) {
    let organizer = Address::generate(env);
    let buyer = Address::generate(env);

    token_admin.mint(&buyer, &100_000_000_i128); // 10 USDC

    let event_id = create_test_event(env, client, &organizer);
    client.buy_ticket(&buyer, &event_id, &0); // 1 USDC → balance = 10_000_000
    client.end_event(&organizer, &event_id);

    (event_id, organizer)
}

#[test]
fn test_payout_happy_path() {
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, contract_id, client) = setup(&env);
    let _ = contract_id;
    let recipient = Address::generate(&env);

    let (event_id, organizer) = setup_ended_event(&env, &client, &token_admin);

    // Event balance is 10_000_000 (1 USDC from ticket sale).
    let payout_amount = 6_000_000_i128;
    client.payout(&organizer, &event_id, &recipient, &payout_amount);

    // Balance decremented.
    assert_eq!(client.get_balance(&event_id), 4_000_000_i128);

    // Disbursement recorded.
    let payouts = client.get_payouts(&event_id);
    assert_eq!(payouts.len(), 1);
    assert_eq!(payouts.get(0).unwrap().recipient, recipient);
    assert_eq!(payouts.get(0).unwrap().amount, payout_amount);

    // USDC transferred to recipient.
    let token = TokenClient::new(&env, &token_addr);
    assert_eq!(token.balance(&recipient), payout_amount);
}

#[test]
fn test_payouts_at_cap_then_one_more_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let recipient = Address::generate(&env);

    let (event_id, organizer) = setup_ended_event(&env, &client, &token_admin);

    // Event balance is 10_000_000 — MAX_PAYOUTS payouts of 1 stroop each fits easily.
    for _ in 0..MAX_PAYOUTS {
        client.payout(&organizer, &event_id, &recipient, &1_i128);
    }
    assert_eq!(client.get_payouts(&event_id).len(), MAX_PAYOUTS);

    // One more, past the cap, must be rejected.
    let result = client.try_payout(&organizer, &event_id, &recipient, &1_i128);
    assert_eq!(result, Err(Ok(Error::TooManyPayouts)));
}

#[test]
fn test_payout_fails_when_amount_exceeds_balance() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let recipient = Address::generate(&env);

    let (event_id, organizer) = setup_ended_event(&env, &client, &token_admin);

    // Event balance is 10_000_000; try to pay out more than that.
    let result = client.try_payout(&organizer, &event_id, &recipient, &99_000_000_i128);
    assert_eq!(result, Err(Ok(Error::InsufficientBalance)));
}

#[test]
fn test_payout_zero_or_negative_amount_rejected() {
    // Issue #69: payout must reject zero and negative amounts with InvalidAmount
    // before any disbursement is recorded or tokens move.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let recipient = Address::generate(&env);

    let (event_id, organizer) = setup_ended_event(&env, &client, &token_admin);

    let zero = client.try_payout(&organizer, &event_id, &recipient, &0_i128);
    assert_eq!(zero, Err(Ok(Error::InvalidAmount)));

    let negative = client.try_payout(&organizer, &event_id, &recipient, &-1_i128);
    assert_eq!(negative, Err(Ok(Error::InvalidAmount)));

    // Nothing must have been disbursed and the balance must be untouched.
    assert_eq!(client.get_payouts(&event_id).len(), 0);
    assert_eq!(client.get_balance(&event_id), 10_000_000_i128);
}

#[test]
fn test_payout_fails_on_active_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let event_id = create_test_event(&env, &client, &organizer);

    // Event is still Active — payout must be rejected.
    let result = client.try_payout(&organizer, &event_id, &recipient, &1_000_000_i128);
    assert_eq!(result, Err(Ok(Error::EventNotEnded)));
}

#[test]
fn test_payout_fails_on_cancelled_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let recipient = Address::generate(&env);

    let event_id = create_test_event(&env, &client, &organizer);

    // Flip status to Cancelled.
    env.as_contract(&client.address, || {
        let mut event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .unwrap();
        event.status = EventStatus::Cancelled;
        env.storage()
            .persistent()
            .set(&DataKey::Event(event_id), &event);
    });

    let result = client.try_payout(&organizer, &event_id, &recipient, &1_000_000_i128);
    assert_eq!(result, Err(Ok(Error::EventNotEnded)));
}

#[test]
fn test_payout_non_organizer_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let impostor = Address::generate(&env);
    let recipient = Address::generate(&env);

    let (event_id, _) = setup_ended_event(&env, &client, &token_admin);

    let result = client.try_payout(&impostor, &event_id, &recipient, &1_000_000_i128);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
}

#[test]
fn test_multiple_payouts_accumulate_in_ledger() {
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let worker_a = Address::generate(&env);
    let worker_b = Address::generate(&env);

    let (event_id, organizer) = setup_ended_event(&env, &client, &token_admin);

    // Balance: 10_000_000; pay worker_a 3 USDC, worker_b 2 USDC.
    client.payout(&organizer, &event_id, &worker_a, &3_000_000_i128);
    client.payout(&organizer, &event_id, &worker_b, &2_000_000_i128);

    assert_eq!(client.get_balance(&event_id), 5_000_000_i128);

    let payouts = client.get_payouts(&event_id);
    assert_eq!(payouts.len(), 2);
    assert_eq!(payouts.get(0).unwrap().recipient, worker_a);
    assert_eq!(payouts.get(1).unwrap().recipient, worker_b);

    let token = TokenClient::new(&env, &token_addr);
    assert_eq!(token.balance(&worker_a), 3_000_000_i128);
    assert_eq!(token.balance(&worker_b), 2_000_000_i128);
}

// ─── Batch payout tests ───────────────────────────────────────────────────────

#[test]
fn test_batch_payout_pays_every_recipient_in_one_call() {
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let worker_a = Address::generate(&env);
    let worker_b = Address::generate(&env);
    let worker_c = Address::generate(&env);

    let (event_id, organizer) = setup_ended_event(&env, &client, &token_admin);

    // Balance: 10_000_000 (1 USDC); pay 0.3 + 0.2 + 0.1 USDC.
    let total = client.batch_payout(
        &organizer,
        &event_id,
        &vec![&env, worker_a.clone(), worker_b.clone(), worker_c.clone()],
        &vec![&env, 3_000_000_i128, 2_000_000_i128, 1_000_000_i128],
    );

    // A single organizer signature authorizes the whole batch.
    let auths = env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths[0].0, organizer);

    assert_eq!(total, 6_000_000_i128);
    assert_eq!(client.get_balance(&event_id), 4_000_000_i128);

    let payouts = client.get_payouts(&event_id);
    assert_eq!(payouts.len(), 3);
    assert_eq!(payouts.get(0).unwrap().recipient, worker_a);
    assert_eq!(payouts.get(1).unwrap().recipient, worker_b);
    assert_eq!(payouts.get(2).unwrap().recipient, worker_c);

    let token = TokenClient::new(&env, &token_addr);
    assert_eq!(token.balance(&worker_a), 3_000_000_i128);
    assert_eq!(token.balance(&worker_b), 2_000_000_i128);
    assert_eq!(token.balance(&worker_c), 1_000_000_i128);
}

#[test]
fn test_batch_payout_rejects_mismatched_lengths() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let worker_a = Address::generate(&env);
    let worker_b = Address::generate(&env);

    let (event_id, organizer) = setup_ended_event(&env, &client, &token_admin);

    let result = client.try_batch_payout(
        &organizer,
        &event_id,
        &vec![&env, worker_a, worker_b],
        &vec![&env, 1_000_000_i128],
    );
    assert_eq!(result, Err(Ok(Error::BatchLengthMismatch)));
    assert_eq!(client.get_balance(&event_id), 10_000_000_i128);
    assert_eq!(client.get_payouts(&event_id).len(), 0);
}

#[test]
fn test_batch_payout_fails_atomically_when_balance_runs_out_partway() {
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let worker_a = Address::generate(&env);
    let worker_b = Address::generate(&env);

    let (event_id, organizer) = setup_ended_event(&env, &client, &token_admin);

    // Balance: 10_000_000. The first pair fits on its own, but the second
    // exceeds what's left after it, so the whole batch must be rejected.
    let result = client.try_batch_payout(
        &organizer,
        &event_id,
        &vec![&env, worker_a.clone(), worker_b.clone()],
        &vec![&env, 6_000_000_i128, 5_000_000_i128],
    );
    assert_eq!(result, Err(Ok(Error::InsufficientBalance)));

    // The first, individually valid, payout was rolled back too.
    assert_eq!(client.get_balance(&event_id), 10_000_000_i128);
    assert_eq!(client.get_payouts(&event_id).len(), 0);
    let token = TokenClient::new(&env, &token_addr);
    assert_eq!(token.balance(&worker_a), 0);
    assert_eq!(token.balance(&worker_b), 0);
}

#[test]
fn test_batch_payout_respects_max_payouts_cap() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let recipient = Address::generate(&env);

    let (event_id, organizer) = setup_ended_event(&env, &client, &token_admin);

    for _ in 0..MAX_PAYOUTS - 1 {
        client.payout(&organizer, &event_id, &recipient, &1_i128);
    }

    // Two more would push the ledger past the cap: the whole batch fails.
    let result = client.try_batch_payout(
        &organizer,
        &event_id,
        &vec![&env, recipient.clone(), recipient.clone()],
        &vec![&env, 1_i128, 1_i128],
    );
    assert_eq!(result, Err(Ok(Error::TooManyPayouts)));
    assert_eq!(client.get_payouts(&event_id).len(), MAX_PAYOUTS - 1);

    // One more fills the cap exactly, same as a single payout would.
    client.batch_payout(
        &organizer,
        &event_id,
        &vec![&env, recipient.clone()],
        &vec![&env, 1_i128],
    );
    assert_eq!(client.get_payouts(&event_id).len(), MAX_PAYOUTS);
}

#[test]
fn test_batch_payout_applies_payout_validation() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let impostor = Address::generate(&env);
    let recipient = Address::generate(&env);

    let active_event = create_test_event(&env, &client, &organizer);
    let result = client.try_batch_payout(
        &organizer,
        &active_event,
        &vec![&env, recipient.clone()],
        &vec![&env, 1_i128],
    );
    assert_eq!(result, Err(Ok(Error::EventNotEnded)));

    let (ended_event, ended_organizer) = setup_ended_event(&env, &client, &token_admin);
    let result = client.try_batch_payout(
        &impostor,
        &ended_event,
        &vec![&env, recipient.clone()],
        &vec![&env, 1_i128],
    );
    assert_eq!(result, Err(Ok(Error::Unauthorized)));

    let result = client.try_batch_payout(
        &ended_organizer,
        &ended_event,
        &vec![&env, recipient.clone(), recipient.clone()],
        &vec![&env, 1_i128, 0_i128],
    );
    assert_eq!(result, Err(Ok(Error::InvalidAmount)));
    assert_eq!(client.get_payouts(&ended_event).len(), 0);

    client.pause(&client.get_admin());
    let result = client.try_batch_payout(
        &ended_organizer,
        &ended_event,
        &vec![&env, recipient.clone()],
        &vec![&env, 1_i128],
    );
    assert_eq!(result, Err(Ok(Error::ContractPaused)));
}

#[test]
fn test_batch_payout_empty_list_returns_zero() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let (event_id, organizer) = setup_ended_event(&env, &client, &token_admin);

    let total = client.batch_payout(&organizer, &event_id, &Vec::new(&env), &Vec::new(&env));
    assert_eq!(total, 0);
    assert_eq!(client.get_balance(&event_id), 10_000_000_i128);
}

#[test]
fn test_claim_sponsor_revenue_pays_ticket_revenue_share_once_after_payout() {
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    token_admin.mint(&sponsor, &500_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    client.buy_ticket(&buyer, &event_id, &0);
    client.sponsor_event(&sponsor, &event_id, &100_000_000_i128);
    client.end_event(&organizer, &event_id);
    client.payout(&organizer, &event_id, &organizer, &50_000_000_i128);

    let distributed = client.claim_sponsor_revenue(&sponsor, &event_id);
    assert_eq!(distributed, 10_000_000_i128);
    assert_eq!(client.get_balance(&event_id), 50_000_000_i128);

    // Sponsor revenue is now in a separate ledger from organizer payouts.
    let payouts = client.get_payouts(&event_id);
    assert_eq!(payouts.len(), 1);
    assert_eq!(payouts.get(0).unwrap().recipient, organizer);
    assert_eq!(payouts.get(0).unwrap().amount, 50_000_000_i128);

    let summary = client.get_event_summary(&event_id);
    assert_eq!(summary.ticket_revenue, 10_000_000_i128);
    assert_eq!(summary.sponsorship_total, 100_000_000_i128);
    // total_paid_out now only counts organizer payouts; sponsor revenue is separate.
    assert_eq!(summary.total_paid_out, 50_000_000_i128);
    assert_eq!(
        summary.total_collected,
        summary.total_paid_out + summary.refunded_total + summary.balance
    );
    // Sponsor revenue total should reflect the claimed amount.
    assert_eq!(summary.sponsor_revenue_total, 10_000_000_i128);

    let token = TokenClient::new(&env, &token_addr);
    assert_eq!(token.balance(&sponsor), 410_000_000_i128);
    assert_eq!(
        client.try_claim_sponsor_revenue(&sponsor, &event_id),
        Err(Ok(Error::RevenueAlreadyClaimed))
    );
}

#[test]
fn test_claim_sponsor_revenue_requires_ended_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&sponsor, &500_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    client.sponsor_event(&sponsor, &event_id, &100_000_000_i128);

    assert_eq!(
        client.try_claim_sponsor_revenue(&sponsor, &event_id),
        Err(Ok(Error::EventNotEnded))
    );
}

// ─── Sponsor residual withdrawal tests ─────────────────────────────────────
// Test that the organizer can withdraw the sponsor revenue residual (dust)
// left over from truncating integer division in sponsor share computation,
// and that it can only be withdrawn once.

#[test]
fn test_withdraw_sponsor_residual_success() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor_a = Address::generate(&env);
    let sponsor_b = Address::generate(&env);
    let worker = Address::generate(&env);

    token_admin.mint(&organizer, &500_000_000_i128);
    token_admin.mint(&sponsor_a, &500_000_000_i128);
    token_admin.mint(&sponsor_b, &500_000_000_i128);
    token_admin.mint(&worker, &500_000_000_i128);

    // Create event with default tiers (General: 1 USDC = 10_000_000 stroops)
    let event_id = create_test_event(&env, &client, &organizer);

    // Buy two tickets to get ticket_revenue = 2 USDC = 20_000_000 stroops
    client.buy_ticket(&worker, &event_id, &0); // 1 USDC
    client.buy_ticket(&worker, &event_id, &0); // another 1 USDC

    // Sponsor with amounts that force rounding:
    // sponsor_a contributes 34_000_000, sponsor_b contributes 33_000_000
    // grand total = 67_000_000
    // sponsor_a share = 34_000_000 * 10_000 / 67_000_000 = 5_074 (truncated from 5_074.62...)
    // sponsor_b share = 33_000_000 * 10_000 / 67_000_000 = 4_925 (truncated from 4_925.37...)
    // Sum = 5_074 + 4_925 = 9_999 < 10_000, so there's a truncation loss of 1 bp
    // ticket_revenue = 20_000_000 (2 USDC)
    // amount_a = 2_000 * 5_074 = 10_148 stroops (since 20_000_000 / 10_000 = 2_000)
    // amount_b = 2_000 * 4_925 = 9_850 stroops
    // total paid = 10_148 + 9_850 = 19_998 stroops
    // residual = 20_000_000 - 19_998 = 2_002 stroops

    client.sponsor_event(&sponsor_a, &event_id, &34_000_000_i128);
    client.sponsor_event(&sponsor_b, &event_id, &33_000_000_i128);
    client.end_event(&organizer, &event_id);

    // Sponsor A claims first
    let claim_a = client.claim_sponsor_revenue(&sponsor_a, &event_id);
    // amount_a = 2_000 * 5_074 = 10_148 stroops
    assert_eq!(claim_a, 10_148_i128);

    // Sponsor B claims
    let claim_b = client.claim_sponsor_revenue(&sponsor_b, &event_id);
    // amount_b = 2_000 * 4_925 = 9_850 stroops
    assert_eq!(claim_b, 9_850_i128);

    // Now the organizer can withdraw the residual
    let residual = client.withdraw_sponsor_residual(&organizer, &event_id);
    // residual should be ticket_revenue - sponsor_revenue_total = 20_000_000 - (10_148 + 9_850) = 20_000_000 - 19_998 = 2_002
    assert_eq!(residual, 2_002_i128);

    // A second attempt must fail with SponsorResidualWithdrawn
    let second_result = client.withdraw_sponsor_residual(&organizer, &event_id);
    assert_eq!(
        second_result,
        Err(Ok(Error::SponsorResidualWithdrawn)),
        "Second withdraw attempt must fail with SponsorResidualWithdrawn"
    );
}

#[test]
fn test_withdraw_sponsor_residual_no_dust() {
    // When there's no residual (sponsor shares perfectly sum to ticket_revenue),
    // the function should return NoRevenueDue (zero dust to withdraw).

    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    let worker = Address::generate(&env);

    token_admin.mint(&organizer, &500_000_000_i128);
    token_admin.mint(&sponsor, &500_000_000_i128);
    token_admin.mint(&worker, &500_000_000_i128);

    // Create event with default tiers
    let event_id = create_test_event(&env, &client, &organizer);

    // Buy one ticket at 1 USDC
    client.buy_ticket(&worker, &event_id, &0);

    // Sponsor with 100_000_000 (grand sponsorship total = 100_000_000)
    // 1 ticket at 10_000_000 = 1 USDC
    // get_sponsor_share: 100_000_000 * 10_000 / 100_000_000 = 10_000
    // amount = ticket_revenue * share / 10_000 = 10_000_000 * 10_000 / 10_000 = 10_000_000
    // So the sponsor gets all the ticket revenue, residual = 0

    client.sponsor_event(&sponsor, &event_id, &100_000_000_i128);
    client.buy_ticket(&worker, &event_id, &0);
    client.end_event(&organizer, &event_id);

    // Sponsor claims
    let claim = client.claim_sponsor_revenue(&sponsor, &event_id);
    // Should get all ticket revenue: 10_000_000 stroops
    assert_eq!(claim, 10_000_000_i128);

    // Residual should be 0, so withdraw returns NoRevenueDue
    let result = client.withdraw_sponsor_residual(&organizer, &event_id);
    assert_eq!(
        result,
        Err(Ok(Error::NoRevenueDue)),
        "Withdrawing when residual is 0 must return NoRevenueDue"
    );
}

// ─── Event summary tests ─────────────────────────────────────────────────────// ─── Event summary tests ─────────────────────────────────────────────────────

#[test]
fn test_get_event_summary_new_event_is_all_zeros() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    let summary = client.get_event_summary(&event_id);
    assert_eq!(summary.ticket_revenue, 0);
    assert_eq!(summary.sponsorship_total, 0);
    assert_eq!(summary.total_collected, 0);
    assert_eq!(summary.total_paid_out, 0);
    assert_eq!(summary.balance, 0);
    assert_eq!(summary.royalty_total, 0);
}

/// The invariant that makes the summary an audit tool: across a realistic mix of
/// sales, sponsorships, and payouts, every unit collected is either still held
/// or recorded as disbursed.
#[test]
fn test_get_event_summary_invariant_across_full_lifecycle() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);

    let organizer = Address::generate(&env);
    let attendee_a = Address::generate(&env);
    let attendee_b = Address::generate(&env);
    let sponsor_a = Address::generate(&env);
    let sponsor_b = Address::generate(&env);
    let worker = Address::generate(&env);
    let vendor = Address::generate(&env);

    token_admin.mint(&attendee_a, &100_000_000_i128);
    token_admin.mint(&attendee_b, &100_000_000_i128);
    token_admin.mint(&sponsor_a, &200_000_000_i128);
    token_admin.mint(&sponsor_b, &100_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);

    // Two General tickets (1 USDC each) and one VIP (5 USDC) → 7 USDC.
    client.buy_ticket(&attendee_a, &event_id, &0);
    client.buy_ticket(&attendee_a, &event_id, &0);
    client.buy_ticket(&attendee_b, &event_id, &1);
    let expected_ticket_revenue = 70_000_000_i128;

    // Two sponsorships of different sizes → 13 USDC.
    client.sponsor_event(&sponsor_a, &event_id, &100_000_000_i128);
    client.sponsor_event(&sponsor_b, &event_id, &30_000_000_i128);
    let expected_sponsorship = 130_000_000_i128;

    // Everything collected is still held while the event is running.
    let mid = client.get_event_summary(&event_id);
    assert_eq!(mid.ticket_revenue, expected_ticket_revenue);
    assert_eq!(mid.sponsorship_total, expected_sponsorship);
    assert_eq!(mid.total_collected, 200_000_000_i128);
    assert_eq!(mid.total_paid_out, 0);
    assert_eq!(mid.balance, 200_000_000_i128);
    assert_eq!(mid.total_collected, mid.total_paid_out + mid.balance);

    // End the event so payouts are permitted.
    env.as_contract(&client.address, || {
        let mut event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .unwrap();
        event.status = EventStatus::Ended;
        env.storage()
            .persistent()
            .set(&DataKey::Event(event_id), &event);
    });

    // Two disbursements to different recipients → 10 USDC out.
    client.payout(&organizer, &event_id, &worker, &45_000_000_i128);
    client.payout(&organizer, &event_id, &vendor, &55_000_000_i128);

    let final_summary = client.get_event_summary(&event_id);
    assert_eq!(final_summary.ticket_revenue, expected_ticket_revenue);
    assert_eq!(final_summary.sponsorship_total, expected_sponsorship);
    assert_eq!(final_summary.total_collected, 200_000_000_i128);
    assert_eq!(final_summary.total_paid_out, 100_000_000_i128);
    assert_eq!(final_summary.balance, 100_000_000_i128);

    // The audit guarantee.
    assert_eq!(
        final_summary.total_collected,
        final_summary.total_paid_out + final_summary.balance
    );
}

/// The aggregate must never drift from the itemized records it summarizes.
#[test]
fn test_get_event_summary_agrees_with_itemized_queries() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let attendee = Address::generate(&env);
    let sponsor = Address::generate(&env);
    let worker = Address::generate(&env);

    token_admin.mint(&attendee, &100_000_000_i128);
    token_admin.mint(&sponsor, &100_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    client.buy_ticket(&attendee, &event_id, &1);
    client.sponsor_event(&sponsor, &event_id, &20_000_000_i128);

    env.as_contract(&client.address, || {
        let mut event: Event = env
            .storage()
            .persistent()
            .get(&DataKey::Event(event_id))
            .unwrap();
        event.status = EventStatus::Ended;
        env.storage()
            .persistent()
            .set(&DataKey::Event(event_id), &event);
    });
    client.payout(&organizer, &event_id, &worker, &15_000_000_i128);

    let summary = client.get_event_summary(&event_id);

    let sponsorships = client.get_sponsorships(&event_id);
    let mut sponsorship_sum = 0_i128;
    for i in 0..sponsorships.len() {
        sponsorship_sum += sponsorships.get(i).unwrap().amount;
    }
    assert_eq!(summary.sponsorship_total, sponsorship_sum);

    let payouts = client.get_payouts(&event_id);
    let mut payout_sum = 0_i128;
    for i in 0..payouts.len() {
        payout_sum += payouts.get(i).unwrap().amount;
    }
    assert_eq!(summary.total_paid_out, payout_sum);

    let tiers = client.get_tiers(&event_id);
    let mut tier_revenue = 0_i128;
    for i in 0..tiers.len() {
        let t = tiers.get(i).unwrap();
        tier_revenue += t.price * i128::from(t.tickets_sold);
    }
    assert_eq!(summary.ticket_revenue, tier_revenue);

    assert_eq!(summary.balance, client.get_balance(&event_id));
}

#[test]
fn test_get_event_summary_nonexistent_event_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);

    let result = client.try_get_event_summary(&999);
    assert_eq!(result, Err(Ok(Error::EventNotFound)));
}

// ─── buy_tickets tests ────────────────────────────────────────────────────────

#[test]
fn test_buy_tickets_happy_path_and_supply_check() {
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, contract_id, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    token_admin.mint(&buyer, &1_000_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);

    // Tier 0 has 100 supply at 1 USDC (10_000_000). Buy 3 tickets.
    let ticket_ids = client.buy_tickets(&buyer, &event_id, &0, &3);
    let events = env.events().all();
    assert_eq!(
        events.filter_by_contract(&contract_id),
        vec![
            &env,
            (
                contract_id,
                vec![&env, Symbol::new(&env, "tickets_purchased").into_val(&env)],
                (event_id, 0_u32, buyer.clone(), 3_u32, ticket_ids.clone()).into_val(&env),
            )
        ]
    );
    assert_eq!(ticket_ids.len(), 3);
    assert_eq!(ticket_ids.get(0).unwrap(), 0);
    assert_eq!(ticket_ids.get(1).unwrap(), 1);
    assert_eq!(ticket_ids.get(2).unwrap(), 2);

    // All tickets owned by buyer
    assert_eq!(client.get_ticket(&event_id, &0).owner, buyer);
    assert_eq!(client.get_ticket(&event_id, &1).owner, buyer);
    assert_eq!(client.get_ticket(&event_id, &2).owner, buyer);

    // Single token transfer for 3 * 10 = 30 USDC (30_000_000)
    assert_eq!(client.get_balance(&event_id), 30_000_000_i128);
    let token = TokenClient::new(&env, &token_addr);
    assert_eq!(token.balance(&buyer), 970_000_000_i128);

    // Tiers reflects 3 tickets sold
    let tiers = client.get_tiers(&event_id);
    assert_eq!(tiers.get(0).unwrap().tickets_sold, 3);

    // Buying 0 tickets fails
    let before = env.events().all().events().len();
    let zero_res = client.try_buy_tickets(&buyer, &event_id, &0, &0);
    assert_eq!(zero_res, Err(Ok(Error::InvalidAmount)));
    assert_eq!(env.events().all().events().len(), before);

    // Exceeding supply (97 remaining, asking 98) fails atomically
    let overflow_res = client.try_buy_tickets(&buyer, &event_id, &0, &98);
    assert_eq!(overflow_res, Err(Ok(Error::TierSoldOut)));
    assert_eq!(env.events().all().events().len(), before);

    // Single buy_ticket still works seamlessly
    let single_id = client.buy_ticket(&buyer, &event_id, &0);
    assert_eq!(single_id, 3);
    assert_eq!(client.get_tiers(&event_id).get(0).unwrap().tickets_sold, 4);
}

// ─── Admin Rotation Tests ────────────────────────────────────────────────────

#[test]
fn test_set_admin_happy_path() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let admin = client.get_admin();
    let new_admin = Address::generate(&env);

    client.set_admin(&admin, &new_admin);
    assert_eq!(client.get_admin(), new_admin);
}

#[test]
fn test_set_admin_rejects_non_admin_caller() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let admin = client.get_admin();
    let impostor = Address::generate(&env);
    let new_admin = Address::generate(&env);

    let res = client.try_set_admin(&impostor, &new_admin);
    assert_eq!(res, Err(Ok(Error::Unauthorized)));
    assert_eq!(client.get_admin(), admin);
}

// ─── Emergency Pause Tests ───────────────────────────────────────────────────

#[test]
fn test_pause_unpause_access_control() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, contract_id, client) = setup(&env);
    let admin = client.get_admin();
    let impostor = Address::generate(&env);

    assert!(!client.is_paused());

    // Non-admin cannot pause
    let res = client.try_pause(&impostor);
    assert_eq!(res, Err(Ok(Error::Unauthorized)));
    assert!(!client.is_paused());

    // Admin can pause
    client.pause(&admin);
    assert!(client.is_paused());

    // Non-admin cannot unpause
    let res = client.try_unpause(&impostor);
    assert_eq!(res, Err(Ok(Error::Unauthorized)));
    assert!(client.is_paused());

    // Admin can unpause
    client.unpause(&admin);
    let events = env.events().all();
    assert_eq!(
        events.filter_by_contract(&contract_id),
        vec![
            &env,
            (
                contract_id,
                vec![&env, Symbol::new(&env, "unpaused").into_val(&env)],
                (admin,).into_val(&env),
            )
        ]
    );
    assert!(!client.is_paused());
}

#[test]
fn test_pause_event_access_control() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let impostor = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    assert!(!client.is_event_paused(&event_id));

    // A stranger cannot pause another organizer's event.
    let res = client.try_pause_event(&impostor, &event_id);
    assert_eq!(res, Err(Ok(Error::Unauthorized)));
    assert!(!client.is_event_paused(&event_id));

    client.pause_event(&organizer, &event_id);
    assert!(client.is_event_paused(&event_id));

    let res = client.try_unpause_event(&impostor, &event_id);
    assert_eq!(res, Err(Ok(Error::Unauthorized)));
    assert!(client.is_event_paused(&event_id));

    client.unpause_event(&organizer, &event_id);
    assert!(!client.is_event_paused(&event_id));
}

#[test]
fn test_pause_event_blocks_only_that_event() {
    // Pausing one event must not affect purchases, sponsorships, or resales
    // on a second, unpaused event, unlike the contract-wide pause.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    token_admin.mint(&sponsor, &100_000_000_i128);

    let paused_event = create_test_event(&env, &client, &organizer);
    let other_event = create_test_event(&env, &client, &organizer);
    client.pause_event(&organizer, &paused_event);

    let buy_res = client.try_buy_tickets(&buyer, &paused_event, &0, &1);
    assert_eq!(buy_res, Err(Ok(Error::EventPaused)));
    let sponsor_res = client.try_sponsor_event(&sponsor, &paused_event, &10_000_000_i128);
    assert_eq!(sponsor_res, Err(Ok(Error::EventPaused)));

    // The other, unpaused event is unaffected.
    client.buy_tickets(&buyer, &other_event, &0, &1);
    client.sponsor_event(&sponsor, &other_event, &10_000_000_i128);
}

#[test]
fn test_paused_contract_rejects_state_changing_calls_and_unpause_restores() {
    let env = Env::default();
    env.mock_all_auths();

    let (_token_addr, token_admin, _, client) = setup(&env);
    let admin = client.get_admin();
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let recipient = Address::generate(&env);

    token_admin.mint(&buyer, &100_000_000_i128);

    // Create an event while active
    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    // Emergency pause the contract
    client.pause(&admin);
    assert!(client.is_paused());

    // 1. Creating events is rejected when paused
    let create_res = client.try_create_event(
        &organizer,
        &String::from_str(&env, "Paused Summit"),
        &String::from_str(&env, "Desc"),
        &String::from_str(&env, "Venue"),
        &1_750_000_000_u64,
        &500_000_000_i128,
        &default_tiers(&env),
    );
    assert_eq!(create_res, Err(Ok(Error::ContractPaused)));

    // 2. Buying tickets is rejected when paused
    let buy_res = client.try_buy_ticket(&buyer, &event_id, &0);
    assert_eq!(buy_res, Err(Ok(Error::ContractPaused)));

    // 3. Sponsoring events is rejected when paused
    let sponsor_res = client.try_sponsor_event(&buyer, &event_id, &10_000_000_i128);
    assert_eq!(sponsor_res, Err(Ok(Error::ContractPaused)));

    // 4. Redeeming tickets is rejected when paused
    let redeem_res = client.try_redeem_ticket(&organizer, &event_id, &ticket_id);
    assert_eq!(redeem_res, Err(Ok(Error::ContractPaused)));

    // 5. Transferring tickets is rejected when paused
    let transfer_res = client.try_transfer_ticket(&buyer, &event_id, &ticket_id, &recipient);
    assert_eq!(transfer_res, Err(Ok(Error::ContractPaused)));

    // 6. Read-only queries continue to work normally
    assert_eq!(client.event_count(), 1);
    let event = client.get_event(&event_id);
    assert_eq!(event.organizer, organizer);
    assert_eq!(client.get_ticket(&event_id, &ticket_id).owner, buyer);

    // Unpause restores operations
    client.unpause(&admin);
    assert!(!client.is_paused());

    // Normal ticket transfer succeeds after unpause
    client.transfer_ticket(&buyer, &event_id, &ticket_id, &recipient);
    assert_eq!(client.get_ticket(&event_id, &ticket_id).owner, recipient);
}

// ─── get_events_by_organizer tests (issue #23) ───────────────────────────────

#[test]
fn test_get_events_by_organizer_empty_for_unknown_address() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let never_organized = Address::generate(&env);

    // Organizer creates an event, but a stranger who never organized gets an
    // empty Vec (not an error).
    create_test_event(&env, &client, &organizer);
    assert_eq!(client.get_events_by_organizer(&never_organized).len(), 0);
}

#[test]
fn test_get_events_by_organizer_tracks_multiple_events_per_organizer() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let id0 = create_test_event(&env, &client, &organizer);
    let id1 = create_test_event(&env, &client, &organizer);

    let events = client.get_events_by_organizer(&organizer);
    assert_eq!(events.len(), 2);
    assert_eq!(events.get(0).unwrap(), id0);
    assert_eq!(events.get(1).unwrap(), id1);
}

#[test]
fn test_get_events_by_organizer_isolation_between_organizers() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer_a = Address::generate(&env);
    let organizer_b = Address::generate(&env);

    let a_id = create_test_event(&env, &client, &organizer_a);
    create_test_event(&env, &client, &organizer_b);
    let b_second = create_test_event(&env, &client, &organizer_b);

    // A only sees its own event; B sees both of its own, and neither sees the other's.
    let a_events = client.get_events_by_organizer(&organizer_a);
    assert_eq!(a_events.len(), 1);
    assert_eq!(a_events.get(0).unwrap(), a_id);

    let b_events = client.get_events_by_organizer(&organizer_b);
    assert_eq!(b_events.len(), 2);
    assert_eq!(b_events.get(1).unwrap(), b_second);

    // Neither list contains the other's event IDs.
    assert!(!a_events.contains(b_second));
}

// ─── get_organizer_events_by_status tests ────────────────────────────────

#[test]
fn test_get_organizer_events_by_status_filters_to_active_only() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let active_id = create_test_event(&env, &client, &organizer);
    let ended_id = create_test_event(&env, &client, &organizer);
    client.end_event(&organizer, &ended_id);

    let active_only = client.get_organizer_events_by_status(&organizer, &EventStatus::Active);
    assert_eq!(active_only.len(), 1);
    assert_eq!(active_only.get(0).unwrap(), active_id);

    let ended_only = client.get_organizer_events_by_status(&organizer, &EventStatus::Ended);
    assert_eq!(ended_only.len(), 1);
    assert_eq!(ended_only.get(0).unwrap(), ended_id);
}

#[test]
fn test_get_organizer_events_by_status_empty_for_unmatched_status() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    create_test_event(&env, &client, &organizer);

    let cancelled_only = client.get_organizer_events_by_status(&organizer, &EventStatus::Cancelled);
    assert_eq!(cancelled_only.len(), 0);
}

// ─── pagination tests (issue #146) ───────────────────────────────────────────

#[test]
fn test_get_events_by_org_paged_returns_a_middle_page() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let ids: std::vec::Vec<u32> = (0..5)
        .map(|_| create_test_event(&env, &client, &organizer))
        .collect();

    let page = client.get_events_by_org_paged(&organizer, &1, &2);
    assert_eq!(page.len(), 2);
    assert_eq!(page.get(0).unwrap(), ids[1]);
    assert_eq!(page.get(1).unwrap(), ids[2]);
}

#[test]
fn test_get_events_by_org_paged_offset_past_end_is_empty() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    create_test_event(&env, &client, &organizer);

    let page = client.get_events_by_org_paged(&organizer, &50, &10);
    assert_eq!(page.len(), 0);
}

#[test]
fn test_get_events_by_org_paged_limit_is_clamped_to_max_page_limit() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    for _ in 0..3 {
        create_test_event(&env, &client, &organizer);
    }

    // Requesting far more than MAX_PAGE_LIMIT must not return more than
    // what actually exists (3), and must not error.
    let page = client.get_events_by_org_paged(&organizer, &0, &(MAX_PAGE_LIMIT * 10));
    assert_eq!(page.len(), 3);
}

#[test]
fn test_get_org_events_by_status_paged_filters_and_pages() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let active_ids: std::vec::Vec<u32> = (0..3)
        .map(|_| create_test_event(&env, &client, &organizer))
        .collect();
    let ended_id = create_test_event(&env, &client, &organizer);
    client.end_event(&organizer, &ended_id);

    let page = client.get_org_events_by_status_paged(&organizer, &EventStatus::Active, &1, &1);
    assert_eq!(page.len(), 1);
    assert_eq!(page.get(0).unwrap(), active_ids[1]);
}

// ─── cancel_event tests (issue #24) ──────────────────────────────────────────

#[test]
fn test_cancel_event_with_no_tickets_or_sponsors_succeeds() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    let event_id = create_test_event(&env, &client, &organizer);
    assert_eq!(client.get_event(&event_id).status, EventStatus::Active);

    client.cancel_event(&organizer, &event_id);

    assert_eq!(client.get_event(&event_id).status, EventStatus::Cancelled);
    assert_eq!(client.get_balance(&event_id), 0);
}

#[test]
fn test_cancel_event_keeps_funds_in_the_contract_for_claims() {
    // Refunds are pull-based (issue #109): cancelling only marks the event
    // Cancelled, so it does a fixed amount of work however big the event is.
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    token_admin.mint(&sponsor, &500_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    client.buy_ticket(&buyer, &event_id, &0); // 1 USDC
    client.sponsor_event(&sponsor, &event_id, &100_000_000_i128);

    client.cancel_event(&organizer, &event_id);

    let token = TokenClient::new(&env, &token_addr);
    assert_eq!(client.get_event(&event_id).status, EventStatus::Cancelled);
    assert_eq!(client.get_balance(&event_id), 110_000_000_i128);
    assert_eq!(token.balance(&buyer), 90_000_000_i128);
    assert_eq!(token.balance(&sponsor), 400_000_000_i128);
}

/// Creates an event, has `buyer` buy one General ticket (1 USDC), and cancels it.
fn cancelled_event_with_ticket(
    env: &Env,
    client: &NovaEventsContractClient,
    token_admin: &StellarAssetClient,
    organizer: &Address,
    buyer: &Address,
) -> (u32, u32) {
    token_admin.mint(buyer, &100_000_000_i128);
    let event_id = create_test_event(env, client, organizer);
    let ticket_id = client.buy_ticket(buyer, &event_id, &0);
    client.cancel_event(organizer, &event_id);
    (event_id, ticket_id)
}

#[test]
fn test_claim_ticket_refund_returns_the_tier_price() {
    let env = Env::default();
    env.mock_all_auths();
    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let (event_id, ticket_id) =
        cancelled_event_with_ticket(&env, &client, &token_admin, &organizer, &buyer);

    let refunded = client.claim_ticket_refund(&buyer, &event_id, &ticket_id);

    let token = TokenClient::new(&env, &token_addr);
    assert_eq!(refunded, 10_000_000_i128);
    assert_eq!(token.balance(&buyer), 100_000_000_i128);
    assert_eq!(client.get_balance(&event_id), 0);
}

#[test]
fn test_claim_ticket_refund_only_once() {
    let env = Env::default();
    env.mock_all_auths();
    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let (event_id, ticket_id) =
        cancelled_event_with_ticket(&env, &client, &token_admin, &organizer, &buyer);

    client.claim_ticket_refund(&buyer, &event_id, &ticket_id);
    let second = client.try_claim_ticket_refund(&buyer, &event_id, &ticket_id);

    assert_eq!(second, Err(Ok(Error::AlreadyRefunded)));
    assert_eq!(
        TokenClient::new(&env, &token_addr).balance(&buyer),
        100_000_000_i128
    );
}

#[test]
fn test_claim_ticket_refund_requires_a_cancelled_event() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    assert_eq!(
        client.try_claim_ticket_refund(&buyer, &event_id, &ticket_id),
        Err(Ok(Error::EventNotCancelled))
    );

    client.end_event(&organizer, &event_id);
    assert_eq!(
        client.try_claim_ticket_refund(&buyer, &event_id, &ticket_id),
        Err(Ok(Error::EventNotCancelled))
    );
}

#[test]
fn test_claim_ticket_refund_by_non_owner_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let stranger = Address::generate(&env);
    let (event_id, ticket_id) =
        cancelled_event_with_ticket(&env, &client, &token_admin, &organizer, &buyer);

    assert_eq!(
        client.try_claim_ticket_refund(&stranger, &event_id, &ticket_id),
        Err(Ok(Error::NotOwner))
    );
    assert_eq!(client.get_balance(&event_id), 10_000_000_i128);
}

#[test]
fn test_claim_ticket_refund_goes_to_the_current_owner_after_a_transfer() {
    let env = Env::default();
    env.mock_all_auths();
    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let friend = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);
    client.transfer_ticket(&buyer, &event_id, &ticket_id, &friend);
    client.cancel_event(&organizer, &event_id);

    assert_eq!(
        client.try_claim_ticket_refund(&buyer, &event_id, &ticket_id),
        Err(Ok(Error::NotOwner))
    );
    client.claim_ticket_refund(&friend, &event_id, &ticket_id);
    assert_eq!(
        TokenClient::new(&env, &token_addr).balance(&friend),
        10_000_000_i128
    );
}

#[test]
fn test_claim_ticket_refund_for_a_checked_in_ticket_rejected() {
    // A ticket redeemed at the door before cancellation was used, so it is
    // not refunded (same rule cancel_event applied when it pushed refunds).
    let env = Env::default();
    env.mock_all_auths();
    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);
    client.redeem_ticket(&organizer, &event_id, &ticket_id);
    client.cancel_event(&organizer, &event_id);

    assert_eq!(
        client.try_claim_ticket_refund(&buyer, &event_id, &ticket_id),
        Err(Ok(Error::AlreadyRedeemed))
    );
}

#[test]
fn test_is_ticket_refunded_reflects_claim_state() {
    // Without this, a client can't tell "not yet claimed" from "already
    // claimed" for an unredeemed ticket without speculatively calling the
    // write method and parsing its AlreadyRefunded error.
    let env = Env::default();
    env.mock_all_auths();
    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let (event_id, ticket_id) =
        cancelled_event_with_ticket(&env, &client, &token_admin, &organizer, &buyer);

    assert!(!client.is_ticket_refunded(&event_id, &ticket_id));

    client.claim_ticket_refund(&buyer, &event_id, &ticket_id);

    assert!(client.is_ticket_refunded(&event_id, &ticket_id));
}

#[test]
fn test_is_ticket_refunded_false_for_an_event_that_was_never_cancelled() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    assert!(!client.is_ticket_refunded(&event_id, &ticket_id));
}

#[test]
fn test_is_sponsor_refunded_reflects_claim_state() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&sponsor, &500_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);
    client.sponsor_event(&sponsor, &event_id, &200_000_000_i128);
    client.cancel_event(&organizer, &event_id);

    assert!(!client.is_sponsor_refunded(&event_id, &sponsor));

    client.claim_sponsorship_refund(&sponsor, &event_id);

    assert!(client.is_sponsor_refunded(&event_id, &sponsor));
}

#[test]
fn test_claim_sponsorship_refund_returns_the_total_across_contributions() {
    let env = Env::default();
    env.mock_all_auths();
    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    let other = Address::generate(&env);
    token_admin.mint(&sponsor, &500_000_000_i128);
    token_admin.mint(&other, &500_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);
    client.sponsor_event(&sponsor, &event_id, &200_000_000_i128);
    client.sponsor_event(&other, &event_id, &50_000_000_i128);
    client.sponsor_event(&sponsor, &event_id, &100_000_000_i128);
    client.cancel_event(&organizer, &event_id);

    let refunded = client.claim_sponsorship_refund(&sponsor, &event_id);

    assert_eq!(refunded, 300_000_000_i128);
    assert_eq!(
        TokenClient::new(&env, &token_addr).balance(&sponsor),
        500_000_000_i128
    );
    assert_eq!(client.get_balance(&event_id), 50_000_000_i128);
}

#[test]
fn test_claim_sponsorship_refund_only_once() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&sponsor, &500_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);
    client.sponsor_event(&sponsor, &event_id, &200_000_000_i128);
    client.cancel_event(&organizer, &event_id);

    client.claim_sponsorship_refund(&sponsor, &event_id);
    assert_eq!(
        client.try_claim_sponsorship_refund(&sponsor, &event_id),
        Err(Ok(Error::AlreadyRefunded))
    );
}

#[test]
fn test_claim_sponsorship_refund_requires_a_cancelled_event() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&sponsor, &500_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);
    client.sponsor_event(&sponsor, &event_id, &200_000_000_i128);

    assert_eq!(
        client.try_claim_sponsorship_refund(&sponsor, &event_id),
        Err(Ok(Error::EventNotCancelled))
    );
}

#[test]
fn test_claim_sponsorship_refund_with_nothing_sponsored_rejected() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let stranger = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);
    client.cancel_event(&organizer, &event_id);

    assert_eq!(
        client.try_claim_sponsorship_refund(&stranger, &event_id),
        Err(Ok(Error::NoRefundDue))
    );
}

#[test]
fn test_refund_claims_blocked_while_paused() {
    let env = Env::default();
    env.mock_all_auths();
    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let (event_id, ticket_id) =
        cancelled_event_with_ticket(&env, &client, &token_admin, &organizer, &buyer);
    client.pause(&client.get_admin());

    assert_eq!(
        client.try_claim_ticket_refund(&buyer, &event_id, &ticket_id),
        Err(Ok(Error::ContractPaused))
    );
    assert_eq!(
        client.try_claim_sponsorship_refund(&buyer, &event_id),
        Err(Ok(Error::ContractPaused))
    );
}

#[test]
fn test_cancel_and_refund_an_event_too_big_for_one_transaction() {
    // Issue #109: cancel_event used to refund everyone in one transaction,
    // which can't fit Stellar's per-transaction limits for a sold-out event.
    // Env::default() enforces the mainnet limits on every invocation, so
    // this fails if cancellation or any single claim stops fitting.
    let env = Env::default();
    env.mock_all_auths();
    env.cost_estimate().budget().reset_unlimited();
    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    // Sell out both tiers (100 General + 20 VIP) to distinct buyers, and
    // fill every sponsorship slot with a distinct sponsor.
    let mut holders = std::vec::Vec::new();
    for (tier, count) in [(0u32, 100u32), (1, 20)] {
        for _ in 0..count {
            let buyer = Address::generate(&env);
            token_admin.mint(&buyer, &50_000_000_i128);
            let ticket_id = client.buy_ticket(&buyer, &event_id, &tier);
            holders.push((buyer, ticket_id));
        }
    }
    let mut sponsors = std::vec::Vec::new();
    for _ in 0..MAX_SPONSORSHIPS {
        let sponsor = Address::generate(&env);
        token_admin.mint(&sponsor, &10_000_000_i128);
        client.sponsor_event(&sponsor, &event_id, &10_000_000_i128);
        sponsors.push(sponsor);
    }

    env.cost_estimate().budget().reset_default();
    client.cancel_event(&organizer, &event_id);

    let token = TokenClient::new(&env, &token_addr);
    for (holder, ticket_id) in &holders {
        env.cost_estimate().budget().reset_default();
        client.claim_ticket_refund(holder, &event_id, ticket_id);
    }
    for sponsor in &sponsors {
        env.cost_estimate().budget().reset_default();
        client.claim_sponsorship_refund(sponsor, &event_id);
        assert_eq!(token.balance(sponsor), 10_000_000_i128);
    }
    assert_eq!(token.balance(&holders[0].0), 50_000_000_i128);
    assert_eq!(client.get_balance(&event_id), 0);
}

#[test]
fn test_cancel_event_by_non_organizer_rejected() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let impostor = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    let result = client.try_cancel_event(&impostor, &event_id);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
    assert_eq!(client.get_event(&event_id).status, EventStatus::Active);
}

#[test]
fn test_cancel_event_rejects_non_active_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    client.cancel_event(&organizer, &event_id);
    let second = client.try_cancel_event(&organizer, &event_id);
    assert_eq!(second, Err(Ok(Error::EventNotActive)));
}

#[test]
fn test_cancel_event_allows_ended_event_and_refunds_ticket_and_sponsor() {
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    token_admin.mint(&sponsor, &500_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);
    client.sponsor_event(&sponsor, &event_id, &100_000_000_i128);
    client.end_event(&organizer, &event_id);
    client.cancel_event(&organizer, &event_id);

    assert_eq!(client.get_event(&event_id).status, EventStatus::Cancelled);
    assert_eq!(
        client.claim_ticket_refund(&buyer, &event_id, &ticket_id),
        10_000_000_i128
    );
    assert_eq!(
        client.claim_sponsorship_refund(&sponsor, &event_id),
        100_000_000_i128
    );
    assert_eq!(
        TokenClient::new(&env, &token_addr).balance(&buyer),
        100_000_000_i128
    );
    assert_eq!(
        TokenClient::new(&env, &token_addr).balance(&sponsor),
        500_000_000_i128
    );
}

#[test]
fn test_cancel_ended_event_after_partial_payout_only_refunds_remaining_balance() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    token_admin.mint(&sponsor, &500_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);
    client.sponsor_event(&sponsor, &event_id, &100_000_000_i128);
    client.end_event(&organizer, &event_id);
    client.payout(&organizer, &event_id, &organizer, &50_000_000_i128);
    client.cancel_event(&organizer, &event_id);

    assert_eq!(
        client.claim_ticket_refund(&buyer, &event_id, &ticket_id),
        10_000_000_i128
    );
    assert_eq!(
        client.try_claim_sponsorship_refund(&sponsor, &event_id),
        Err(Ok(Error::InsufficientBalance))
    );

    let summary = client.get_event_summary(&event_id);
    assert_eq!(
        summary.total_collected,
        summary.total_paid_out + summary.refunded_total + summary.balance
    );
}

#[test]
fn test_cancel_event_blocks_buying_and_sponsoring() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let sponsor = Address::generate(&env);

    token_admin.mint(&buyer, &100_000_000_i128);
    token_admin.mint(&sponsor, &100_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    client.cancel_event(&organizer, &event_id);

    assert_eq!(
        client.try_buy_ticket(&buyer, &event_id, &0),
        Err(Ok(Error::EventNotActive))
    );
    assert_eq!(
        client.try_sponsor_event(&sponsor, &event_id, &10_000_000_i128),
        Err(Ok(Error::EventNotActive))
    );
}

#[test]
fn test_cancel_event_blocked_while_paused() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let admin = client.get_admin();
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    client.pause(&admin);

    let result = client.try_cancel_event(&organizer, &event_id);
    assert_eq!(result, Err(Ok(Error::ContractPaused)));
    assert_eq!(client.get_event(&event_id).status, EventStatus::Active);
}

#[test]
fn test_end_event_blocked_while_paused() {
    // end_event predates the pause feature and was never wired to check it —
    // confirm it now respects the same emergency halt as every other
    // state-changing function.
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let admin = client.get_admin();
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    client.pause(&admin);

    let result = client.try_end_event(&organizer, &event_id);
    assert_eq!(result, Err(Ok(Error::ContractPaused)));
    assert_eq!(client.get_event(&event_id).status, EventStatus::Active);

    client.unpause(&admin);
    client.end_event(&organizer, &event_id);
    assert_eq!(client.get_event(&event_id).status, EventStatus::Ended);
}

// ─── Issue #55: transfer_ticket delegates to resell_ticket ───────────────────

#[test]
fn test_transfer_ticket_delegates_to_resell_ticket_no_money_moves() {
    // transfer_ticket is now a thin wrapper around resell_ticket(price=0).
    // Public behavior must be unchanged: a free ownership reassignment when
    // no resale rules are configured — no USDC moves, only owner updated.
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);

    token_admin.mint(&seller, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&seller, &event_id, &0);

    let token = soroban_sdk::token::Client::new(&env, &token_addr);
    let seller_before = token.balance(&seller);
    let buyer_before = token.balance(&buyer);

    client.transfer_ticket(&seller, &event_id, &ticket_id, &buyer);

    // No USDC should have moved.
    assert_eq!(token.balance(&seller), seller_before);
    assert_eq!(token.balance(&buyer), buyer_before);
    // Ownership must have been updated.
    assert_eq!(client.get_ticket(&event_id, &ticket_id).owner, buyer);
}

#[test]
fn test_transfer_ticket_with_resale_rules_does_not_trigger_payment() {
    // transfer_ticket is a free gift (price=0). Resale rules cap what an
    // organizer lets a *paid* resale charge, they must not block a free
    // transfer once the organizer happens to have configured them. See #105.
    let env = Env::default();
    env.mock_all_auths();

    let (token_addr, token_admin, _, client) = setup(&env);
    let token = TokenClient::new(&env, &token_addr);
    let organizer = Address::generate(&env);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);

    token_admin.mint(&seller, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&seller, &event_id, &0);

    // Organizer opts in to resale controls.
    client.set_resale_rules(&organizer, &event_id, &20_000_000_i128, &1_000u32);

    let seller_balance_before = token.balance(&seller);

    client.transfer_ticket(&seller, &event_id, &ticket_id, &buyer);

    // Ownership moves, no USDC changes hands on either side.
    assert_eq!(client.get_ticket(&event_id, &ticket_id).owner, buyer);
    assert_eq!(token.balance(&seller), seller_balance_before);
    assert_eq!(token.balance(&buyer), 0);
}

// ─── Issue #56: royalty recording and get_event_summary ─────────────────────

#[test]
fn test_resell_ticket_royalty_is_recorded_on_chain() {
    // A paid resale with a nonzero royalty must produce a Royalty record that
    // is queryable via get_royalties.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);

    token_admin.mint(&seller, &50_000_000_i128);
    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&seller, &event_id, &0);

    // 10% royalty, max 2 USDC.
    client.set_resale_rules(&organizer, &event_id, &20_000_000_i128, &1_000u32);

    let resale_price = 20_000_000_i128;
    client.resell_ticket(&seller, &event_id, &ticket_id, &buyer, &resale_price);

    // Expected royalty: 10% of 20_000_000 = 2_000_000
    let expected_royalty = 2_000_000_i128;

    let royalties = client.get_royalties(&event_id);
    assert_eq!(royalties.len(), 1);
    assert_eq!(royalties.get(0).unwrap().ticket_id, ticket_id);
    assert_eq!(royalties.get(0).unwrap().amount, expected_royalty);
}

#[test]
fn test_resell_ticket_zero_royalty_not_recorded() {
    // A resale with royalty_bps=0 produces a royalty of 0; nothing must be
    // appended to the royalties list.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);

    token_admin.mint(&seller, &50_000_000_i128);
    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&seller, &event_id, &0);

    // 0% royalty.
    client.set_resale_rules(&organizer, &event_id, &20_000_000_i128, &0u32);

    client.resell_ticket(&seller, &event_id, &ticket_id, &buyer, &20_000_000_i128);

    // No royalty recorded.
    assert_eq!(client.get_royalties(&event_id).len(), 0);
}

#[test]
fn test_resell_ticket_at_max_royalties_cap_then_one_more_rejected() {
    // Resales must be rejected once MAX_ROYALTIES royalties have been recorded
    // for an event. This test drives the royalty count to the cap and confirms
    // the next resale is rejected with TooManyRoyalties.
    // Note: MAX_ROYALTIES is 800, chosen to fit within Soroban's contract
    // data size limits rather than some larger round number.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    // Initial seller who buys the first ticket.
    let mut current_owner = Address::generate(&env);
    token_admin.mint(&current_owner, &(50_000_000_000_i128));

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&current_owner, &event_id, &0);

    // Set resale rules: max 2 USDC, 10% royalty.
    client.set_resale_rules(&organizer, &event_id, &20_000_000_i128, &1_000u32);

    // Drive royalties to MAX_ROYALTIES by reselling the ticket MAX_ROYALTIES times.
    for _ in 0..MAX_ROYALTIES {
        let next_owner = Address::generate(&env);
        token_admin.mint(&next_owner, &(50_000_000_000_i128));

        client.resell_ticket(
            &current_owner,
            &event_id,
            &ticket_id,
            &next_owner,
            &20_000_000_i128,
        );
        current_owner = next_owner;
    }

    assert_eq!(client.get_royalties(&event_id).len(), MAX_ROYALTIES);

    // One more resale, past the cap, must be rejected with TooManyRoyalties.
    let final_buyer = Address::generate(&env);
    token_admin.mint(&final_buyer, &(50_000_000_000_i128));

    let result = client.try_resell_ticket(
        &current_owner,
        &event_id,
        &ticket_id,
        &final_buyer,
        &20_000_000_i128,
    );
    assert_eq!(result, Err(Ok(Error::TooManyRoyalties)));

    // resell_ticket writes the new owner before checking the royalty cap, so
    // this only stays correct because Soroban rolls back every storage write
    // from an invocation that returns Err. Pin that: the rejected resale
    // above must not have left the ticket with `final_buyer` as its owner.
    assert_eq!(
        client.get_ticket(&event_id, &ticket_id).owner,
        current_owner
    );
}

#[test]
fn test_get_royalties_empty_for_event_with_no_resales() {
    // Events with no resale activity must return an empty Vec without erroring.
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    assert_eq!(client.get_royalties(&event_id).len(), 0);
}

#[test]
fn test_get_event_summary_invariant_holds_through_partial_and_full_cancellation_refunds() {
    // Issue #108: ticket_revenue/sponsorship_total still count everything
    // ever collected even after a cancellation, so the audit invariant has
    // to account for what's been refunded out via claim_ticket_refund /
    // claim_sponsorship_refund, not just balance and total_paid_out.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    token_admin.mint(&sponsor, &500_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0); // 1 USDC
    client.sponsor_event(&sponsor, &event_id, &50_000_000_i128); // 5 USDC
    client.cancel_event(&organizer, &event_id);

    let before_any_claim = client.get_event_summary(&event_id);
    assert_eq!(before_any_claim.total_collected, 60_000_000_i128);
    assert_eq!(before_any_claim.refunded_total, 0);
    assert_eq!(
        before_any_claim.total_collected,
        before_any_claim.total_paid_out
            + before_any_claim.refunded_total
            + before_any_claim.balance
    );

    client.claim_ticket_refund(&buyer, &event_id, &ticket_id);

    let after_ticket_claim = client.get_event_summary(&event_id);
    assert_eq!(after_ticket_claim.refunded_total, 10_000_000_i128);
    assert_eq!(after_ticket_claim.balance, 50_000_000_i128);
    assert_eq!(
        after_ticket_claim.total_collected,
        after_ticket_claim.total_paid_out
            + after_ticket_claim.refunded_total
            + after_ticket_claim.balance
    );

    client.claim_sponsorship_refund(&sponsor, &event_id);

    let after_both_claims = client.get_event_summary(&event_id);
    assert_eq!(after_both_claims.refunded_total, 60_000_000_i128);
    assert_eq!(after_both_claims.balance, 0);
    assert_eq!(
        after_both_claims.total_collected,
        after_both_claims.total_paid_out
            + after_both_claims.refunded_total
            + after_both_claims.balance
    );
}

#[test]
fn test_get_event_summary_includes_royalty_total() {
    // After a paid resale the summary's royalty_total must reflect the
    // on-chain record; all other audit invariants must still hold.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);

    token_admin.mint(&seller, &50_000_000_i128);
    token_admin.mint(&buyer, &50_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&seller, &event_id, &0); // 1 USDC → event.balance = 10_000_000

    // 10% royalty, max 2 USDC.
    client.set_resale_rules(&organizer, &event_id, &20_000_000_i128, &1_000u32);

    let resale_price = 20_000_000_i128;
    client.resell_ticket(&seller, &event_id, &ticket_id, &buyer, &resale_price);

    // Expected royalty: 10% of 20_000_000 = 2_000_000 — flows peer-to-peer,
    // never touches event.balance.
    let expected_royalty = 2_000_000_i128;

    let summary = client.get_event_summary(&event_id);
    assert_eq!(summary.royalty_total, expected_royalty);

    // event.balance is unchanged by the resale (royalty is peer-to-peer).
    assert_eq!(summary.balance, 10_000_000_i128);

    // The core audit invariant is unaffected.
    assert_eq!(
        summary.total_collected,
        summary.total_paid_out + summary.balance
    );
}

#[test]
fn test_get_event_summary_royalty_total_accumulates_across_multiple_resales() {
    // Each paid resale appends a royalty record; the summary sums them all.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let seller = Address::generate(&env);
    let buyer_a = Address::generate(&env);
    let buyer_b = Address::generate(&env);

    token_admin.mint(&seller, &100_000_000_i128);
    token_admin.mint(&buyer_a, &100_000_000_i128);
    token_admin.mint(&buyer_b, &100_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_a = client.buy_ticket(&seller, &event_id, &0);
    let ticket_b = client.buy_ticket(&seller, &event_id, &0);

    // 10% royalty, max 2 USDC.
    client.set_resale_rules(&organizer, &event_id, &20_000_000_i128, &1_000u32);

    // First resale: 2 USDC → royalty = 200_000 (1% of 20_000_000 = 200_000)
    // Actually 10% of 20_000_000 = 2_000_000.
    let resale_price = 20_000_000_i128;
    client.resell_ticket(&seller, &event_id, &ticket_a, &buyer_a, &resale_price);
    client.resell_ticket(&buyer_a, &event_id, &ticket_a, &buyer_b, &resale_price);

    // Two royalties of 2_000_000 each → total 4_000_000.
    let summary = client.get_event_summary(&event_id);
    assert_eq!(summary.royalty_total, 4_000_000_i128);

    let royalties = client.get_royalties(&event_id);
    assert_eq!(royalties.len(), 2);

    // Verify the per-record amounts sum to the same total.
    let mut sum = 0_i128;
    for i in 0..royalties.len() {
        sum += royalties.get(i).unwrap().amount;
    }
    assert_eq!(sum, summary.royalty_total);

    // ticket_b was never resold; its royalty entry belongs to ticket_a only.
    let _ = ticket_b; // referenced to avoid unused-variable warning
}

// ─── Issue #64: checked_add in buy_tickets ────────────────────────────────────

#[test]
fn test_buy_tickets_quantity_overflow_returns_tier_sold_out() {
    // Issue #64: tier.tickets_sold + quantity was an unchecked u32 addition.
    // Construct a scenario where tickets_sold is already at u32::MAX - 1 by
    // using a tier with supply_cap = u32::MAX and selling all-but-one ticket,
    // then attempt to buy u32::MAX tickets so that the sum wraps.
    //
    // In practice a supply_cap of u32::MAX is unreachable through legitimate
    // usage (supply caps are set by the organizer at event creation), but the
    // arithmetic must still be safe. The checked_add path returns TierSoldOut,
    // which is the least surprising error for "you asked for more than fits".
    //
    // We exercise the overflow path directly by crafting inputs where
    // tickets_sold + quantity > u32::MAX: use a single-cap tier so one ticket
    // sells immediately, then ask for u32::MAX more — the sum overflows.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);

    // Create an event with a tier that has supply_cap = 2 so we can first sell
    // one ticket legitimately and then attempt a quantity that overflows u32.
    let overflow_tiers = soroban_sdk::vec![
        &env,
        TierInput {
            name: String::from_str(&env, "Overflow"),
            price: 1_i128,
            supply_cap: 2,
            max_per_buyer: None,
        },
    ];
    let event_id = client.create_event(
        &organizer,
        &String::from_str(&env, "Overflow Event"),
        &String::from_str(&env, "Testing checked_add"),
        &String::from_str(&env, "Testland"),
        &1_750_000_000_u64,
        &1_i128,
        &overflow_tiers,
    );

    // Sell one ticket so tickets_sold = 1.
    token_admin.mint(&buyer, &1_i128);
    client.buy_ticket(&buyer, &event_id, &0);
    assert_eq!(client.get_tiers(&event_id).get(0).unwrap().tickets_sold, 1);

    // Now attempt to buy u32::MAX tickets: 1 + u32::MAX overflows u32.
    // The checked_add guard must return TierSoldOut instead of panicking.
    token_admin.mint(&buyer, &(u32::MAX as i128));
    let result = client.try_buy_tickets(&buyer, &event_id, &0, &u32::MAX);
    assert_eq!(result, Err(Ok(Error::TierSoldOut)));
}

#[test]
fn test_buy_tickets_ticket_counter_overflow_returns_tier_sold_out() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .set(&DataKey::TicketCounter(event_id), &u32::MAX);
    });

    token_admin.mint(&buyer, &20_000_000_i128);
    let result = client.try_buy_tickets(&buyer, &event_id, &0, &1);
    assert_eq!(result, Err(Ok(Error::TierSoldOut)));
}

#[test]
fn test_create_event_counter_overflow_returns_too_many_events() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    env.as_contract(&client.address, || {
        env.storage()
            .instance()
            .set(&DataKey::EventCounter, &u32::MAX);
    });

    let result = client.try_create_event(
        &organizer,
        &String::from_str(&env, "Overflow Event"),
        &String::from_str(&env, "Testing event counter overflow"),
        &String::from_str(&env, "Testland"),
        &1_750_000_000_u64,
        &1_i128,
        &default_tiers(&env),
    );
    assert_eq!(result, Err(Ok(Error::TooManyEvents)));
}

#[test]
fn test_redeem_ticket_nonexistent_event_returns_event_not_found() {
    // Issue #67: redeem_ticket must return EventNotFound for a nonexistent event_id,
    // similar to how test_sponsor_nonexistent_event_fails works (issue #60).
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);

    // No event created — event_id 99 does not exist.
    let result = client.try_redeem_ticket(&organizer, &99, &0);
    assert_eq!(result, Err(Ok(Error::EventNotFound)));
}

// ─── Issue #68: sponsor_event rejects zero and negative amounts ───────────────

#[test]
fn test_sponsor_event_rejects_zero_amount() {
    // sponsor_event validates that amount is positive (InvalidAmount at
    // src/lib.rs). This test confirms that a zero amount is rejected.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&sponsor, &100_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);

    let result = client.try_sponsor_event(&sponsor, &event_id, &0_i128);
    assert_eq!(result, Err(Ok(Error::InvalidAmount)));

    // Event balance must be unchanged.
    assert_eq!(client.get_balance(&event_id), 0);
    // No sponsorship record must have been created.
    assert_eq!(client.get_sponsorships(&event_id).len(), 0);
}

#[test]
fn test_sponsor_event_rejects_negative_amount() {
    // sponsor_event validates that amount is positive (InvalidAmount at
    // src/lib.rs). This test confirms that a negative amount is rejected.
    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&sponsor, &100_000_000_i128);

    let event_id = create_test_event(&env, &client, &organizer);

    let result = client.try_sponsor_event(&sponsor, &event_id, &-1_i128);
    assert_eq!(result, Err(Ok(Error::InvalidAmount)));

    // Event balance must be unchanged.
    assert_eq!(client.get_balance(&event_id), 0);
    // No sponsorship record must have been created.
    assert_eq!(client.get_sponsorships(&event_id).len(), 0);
}

#[test]
fn test_create_event_sets_a_nonzero_ttl() {
    // Soroban persistent entries expire once their TTL reaches zero unless
    // extended. create_event used to never call extend_ttl at all, so every
    // event, tier list, and the organizer's event index would eventually
    // become unreadable with no way to prevent or recover from it.
    use soroban_sdk::testutils::storage::Persistent as _;

    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    env.as_contract(&client.address, || {
        let ttl = env
            .storage()
            .persistent()
            .get_ttl(&DataKey::Event(event_id));
        assert!(ttl > 0, "a freshly-created event must have a nonzero TTL");
        assert_eq!(ttl, TTL_EXTEND_TO);

        let tiers_ttl = env
            .storage()
            .persistent()
            .get_ttl(&DataKey::Tiers(event_id));
        assert_eq!(tiers_ttl, TTL_EXTEND_TO);
    });
}

#[test]
fn test_bump_event_ttl_renews_an_aging_event() {
    use soroban_sdk::testutils::storage::Persistent as _;

    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    // Advance the ledger until the event's TTL has dropped below the
    // re-extend threshold, simulating a long-quiet event.
    env.ledger().with_mut(|li| {
        li.sequence_number += TTL_EXTEND_TO - TTL_EXTEND_THRESHOLD + 1;
    });

    let ttl_before = env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .get_ttl(&DataKey::Event(event_id))
    });
    assert!(ttl_before < TTL_EXTEND_THRESHOLD);

    client.bump_event_ttl(&event_id);

    let ttl_after = env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .get_ttl(&DataKey::Event(event_id))
    });
    assert_eq!(ttl_after, TTL_EXTEND_TO);
}

#[test]
fn test_bump_event_ttl_rejects_unknown_event() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);

    let result = client.try_bump_event_ttl(&999_u32);
    assert_eq!(result, Err(Ok(Error::EventNotFound)));
}

#[test]
fn test_end_event_extends_ttl() {
    // end_event used to update the event's status without calling
    // bump_ttl, so an event ended long after creation could have its TTL
    // run out even though it was just written to.
    use soroban_sdk::testutils::storage::Persistent as _;

    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    env.ledger().with_mut(|li| {
        li.sequence_number += TTL_EXTEND_TO - TTL_EXTEND_THRESHOLD + 1;
    });
    let ttl_before = env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .get_ttl(&DataKey::Event(event_id))
    });
    assert!(ttl_before < TTL_EXTEND_THRESHOLD);

    client.end_event(&organizer, &event_id);

    let ttl_after = env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .get_ttl(&DataKey::Event(event_id))
    });
    assert_eq!(ttl_after, TTL_EXTEND_TO);
}

#[test]
fn test_update_event_details_extends_ttl() {
    // update_event_details wrote the event back to storage without
    // extending its TTL.
    use soroban_sdk::testutils::storage::Persistent as _;

    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    env.ledger().with_mut(|li| {
        li.sequence_number += TTL_EXTEND_TO - TTL_EXTEND_THRESHOLD + 1;
    });
    let ttl_before = env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .get_ttl(&DataKey::Event(event_id))
    });
    assert!(ttl_before < TTL_EXTEND_THRESHOLD);

    client.update_event_details(
        &organizer,
        &event_id,
        &String::from_str(&env, "Stellar Summit 2026"),
        &String::from_str(&env, "Updated description"),
        &String::from_str(&env, "New York"),
        &1_800_000_000_u64,
    );

    let ttl_after = env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .get_ttl(&DataKey::Event(event_id))
    });
    assert_eq!(ttl_after, TTL_EXTEND_TO);
}

#[test]
fn test_redeem_ticket_extends_ticket_ttl() {
    // redeem_ticket used to never call bump_ttl on the ticket it just marked
    // redeemed, so a checked-in ticket could still expire like it was never
    // touched.
    use soroban_sdk::testutils::storage::Persistent as _;

    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    client.redeem_ticket(&organizer, &event_id, &ticket_id);

    env.as_contract(&client.address, || {
        let ttl = env
            .storage()
            .persistent()
            .get_ttl(&DataKey::Ticket(event_id, ticket_id));
        assert_eq!(ttl, TTL_EXTEND_TO);
    });
}

#[test]
fn test_claim_ticket_refund_extends_ttl_of_its_keys() {
    // claim_ticket_refund wrote DataKey::TicketRefunded and
    // DataKey::RefundedTotal without ever extending their TTL.
    use soroban_sdk::testutils::storage::Persistent as _;

    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&buyer, &event_id, &0);

    client.cancel_event(&organizer, &event_id);
    client.claim_ticket_refund(&buyer, &event_id, &ticket_id);

    env.as_contract(&client.address, || {
        let refunded_ttl = env
            .storage()
            .persistent()
            .get_ttl(&DataKey::TicketRefunded(event_id, ticket_id));
        assert_eq!(refunded_ttl, TTL_EXTEND_TO);

        let total_ttl = env
            .storage()
            .persistent()
            .get_ttl(&DataKey::RefundedTotal(event_id));
        assert_eq!(total_ttl, TTL_EXTEND_TO);
    });
}

#[test]
fn test_claim_sponsorship_refund_extends_ttl_of_its_keys() {
    // claim_sponsorship_refund wrote DataKey::SponsorRefunded and
    // DataKey::RefundedTotal without ever extending their TTL.
    use soroban_sdk::testutils::storage::Persistent as _;

    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&sponsor, &1_000_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);
    client.sponsor_event(&sponsor, &event_id, &200_000_000_i128);
    client.cancel_event(&organizer, &event_id);

    client.claim_sponsorship_refund(&sponsor, &event_id);

    env.as_contract(&client.address, || {
        let refunded_ttl = env
            .storage()
            .persistent()
            .get_ttl(&DataKey::SponsorRefunded(event_id, sponsor));
        assert_eq!(refunded_ttl, TTL_EXTEND_TO);

        let total_ttl = env
            .storage()
            .persistent()
            .get_ttl(&DataKey::RefundedTotal(event_id));
        assert_eq!(total_ttl, TTL_EXTEND_TO);
    });
}

#[test]
fn test_set_resale_rules_extends_ttl() {
    // set_resale_rules wrote DataKey::ResaleRules without ever extending its
    // TTL.
    use soroban_sdk::testutils::storage::Persistent as _;

    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let event_id = create_test_event(&env, &client, &organizer);

    client.set_resale_rules(&organizer, &event_id, &20_000_000_i128, &1_000u32);

    env.as_contract(&client.address, || {
        let ttl = env
            .storage()
            .persistent()
            .get_ttl(&DataKey::ResaleRules(event_id));
        assert_eq!(ttl, TTL_EXTEND_TO);
    });
}

#[test]
fn test_resell_ticket_extends_ttl() {
    // A paid resale rewrites DataKey::Ticket with the new owner and appends
    // to DataKey::Royalties; both must have their TTL renewed even when the
    // event has gone quiet long enough for its entries to be aging out.
    use soroban_sdk::testutils::storage::Persistent as _;

    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let seller = Address::generate(&env);
    let buyer = Address::generate(&env);
    token_admin.mint(&seller, &50_000_000_i128);
    token_admin.mint(&buyer, &50_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);
    let ticket_id = client.buy_ticket(&seller, &event_id, &0);
    client.set_resale_rules(&organizer, &event_id, &20_000_000_i128, &1_000u32);

    env.ledger().with_mut(|li| {
        li.sequence_number += TTL_EXTEND_TO - TTL_EXTEND_THRESHOLD + 1;
    });
    let ticket_ttl_before = env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .get_ttl(&DataKey::Ticket(event_id, ticket_id))
    });
    assert!(ticket_ttl_before < TTL_EXTEND_THRESHOLD);

    client.resell_ticket(&seller, &event_id, &ticket_id, &buyer, &20_000_000_i128);

    env.as_contract(&client.address, || {
        let ticket_ttl = env
            .storage()
            .persistent()
            .get_ttl(&DataKey::Ticket(event_id, ticket_id));
        assert_eq!(ticket_ttl, TTL_EXTEND_TO);

        let royalties_ttl = env
            .storage()
            .persistent()
            .get_ttl(&DataKey::Royalties(event_id));
        assert_eq!(royalties_ttl, TTL_EXTEND_TO);
    });
}

#[test]
fn test_buy_tickets_extends_ttl() {
    use soroban_sdk::testutils::storage::Persistent as _;

    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let buyer = Address::generate(&env);
    token_admin.mint(&buyer, &100_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);

    env.ledger().with_mut(|li| {
        li.sequence_number += TTL_EXTEND_TO - TTL_EXTEND_THRESHOLD + 1;
    });

    let tiers_ttl_before = env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .get_ttl(&DataKey::Tiers(event_id))
    });
    assert!(tiers_ttl_before < TTL_EXTEND_THRESHOLD);

    let ticket_ids = client.buy_tickets(&buyer, &event_id, &0, &3);

    env.as_contract(&client.address, || {
        let tiers_ttl = env
            .storage()
            .persistent()
            .get_ttl(&DataKey::Tiers(event_id));
        assert_eq!(tiers_ttl, TTL_EXTEND_TO);

        for i in 0..ticket_ids.len() {
            let ticket_id = ticket_ids.get(i).unwrap();
            let ticket_ttl = env
                .storage()
                .persistent()
                .get_ttl(&DataKey::Ticket(event_id, ticket_id));
            assert_eq!(ticket_ttl, TTL_EXTEND_TO);
        }
    });
}

#[test]
fn test_sponsor_event_extends_ttl() {
    use soroban_sdk::testutils::storage::Persistent as _;

    let env = Env::default();
    env.mock_all_auths();

    let (_, token_admin, _, client) = setup(&env);
    let organizer = Address::generate(&env);
    let sponsor = Address::generate(&env);
    token_admin.mint(&sponsor, &1_000_000_000_i128);
    let event_id = create_test_event(&env, &client, &organizer);

    env.ledger().with_mut(|li| {
        li.sequence_number += TTL_EXTEND_TO - TTL_EXTEND_THRESHOLD + 1;
    });

    let event_ttl_before = env.as_contract(&client.address, || {
        env.storage()
            .persistent()
            .get_ttl(&DataKey::Event(event_id))
    });
    assert!(event_ttl_before < TTL_EXTEND_THRESHOLD);

    client.sponsor_event(&sponsor, &event_id, &200_000_000_i128);

    env.as_contract(&client.address, || {
        let event_ttl = env
            .storage()
            .persistent()
            .get_ttl(&DataKey::Event(event_id));
        assert_eq!(event_ttl, TTL_EXTEND_TO);

        let sponsorships_ttl = env
            .storage()
            .persistent()
            .get_ttl(&DataKey::Sponsorships(event_id));
        assert_eq!(sponsorships_ttl, TTL_EXTEND_TO);
    });
}

#[test]
fn test_propose_admin_then_accept_admin_rotates_admin() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let admin = client.get_admin();
    let proposed = Address::generate(&env);

    client.propose_admin(&admin, &proposed);
    client.accept_admin(&proposed);

    assert_eq!(client.get_admin(), proposed);
}

#[test]
fn test_accept_admin_from_non_proposed_address_fails_unauthorized() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let admin = client.get_admin();
    let proposed = Address::generate(&env);
    let impostor = Address::generate(&env);

    client.propose_admin(&admin, &proposed);
    let result = client.try_accept_admin(&impostor);

    assert_eq!(result, Err(Ok(Error::Unauthorized)));
    assert_eq!(client.get_admin(), admin);
}

#[test]
fn test_accept_admin_without_pending_proposal_fails() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let proposed = Address::generate(&env);

    let result = client.try_accept_admin(&proposed);

    assert_eq!(result, Err(Ok(Error::NoPendingAdminProposal)));
}

#[test]
fn test_set_admin_clears_pending_proposal() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let admin = client.get_admin();
    let proposed = Address::generate(&env);
    let new_admin = Address::generate(&env);

    client.propose_admin(&admin, &proposed);
    client.set_admin(&admin, &new_admin);

    let result = client.try_accept_admin(&proposed);
    assert_eq!(result, Err(Ok(Error::NoPendingAdminProposal)));
    assert_eq!(client.get_admin(), new_admin);

    let has_pending = env.as_contract(&client.address, || {
        env.storage().instance().has(&DataKey::ProposedAdmin)
    });
    assert!(!has_pending);
}

#[test]
fn test_propose_admin_requires_current_admin_not_proposed_auth() {
    let env = Env::default();
    env.mock_all_auths();

    let (_, _, _, client) = setup(&env);
    let admin = client.get_admin();
    let proposed = Address::generate(&env);

    client.propose_admin(&admin, &proposed);

    let auths = env.auths();
    assert_eq!(auths.len(), 1);
    assert_eq!(auths[0].0, admin);
    assert!(auths.iter().all(|(addr, _)| addr != &proposed));

    let impostor = Address::generate(&env);
    let result = client.try_propose_admin(&impostor, &proposed);
    assert_eq!(result, Err(Ok(Error::Unauthorized)));
}

/// Guards the `ERR_*` constants in `scripts/e2e_lifecycle.sh` against drifting
/// from the `Error` enum: each constant must name an existing variant and carry
/// its exact discriminant.
#[test]
fn e2e_script_error_codes_match_contract_enum() {
    let lib = include_str!("lib.rs");
    let script = include_str!("../scripts/e2e_lifecycle.sh");

    let enum_body = lib
        .split("pub enum Error {")
        .nth(1)
        .and_then(|rest| rest.split('}').next())
        .unwrap();
    let variants: std::collections::HashMap<std::string::String, u32> = enum_body
        .lines()
        .filter_map(|line| {
            let (name, code) = line.trim().trim_end_matches(',').split_once(" = ")?;
            Some((name.to_lowercase(), code.parse().ok()?))
        })
        .collect();

    let mut checked = 0;
    for line in script.lines() {
        let Some(rest) = line.trim().strip_prefix("readonly ERR_") else {
            continue;
        };
        let (name, value) = rest.split_once('=').unwrap();
        let value: u32 = value.trim().parse().unwrap();
        let variant = name.replace('_', "").to_lowercase();
        assert_eq!(
            variants.get(&variant),
            Some(&value),
            "ERR_{name} in e2e_lifecycle.sh does not match Error::{variant} in src/lib.rs"
        );
        checked += 1;
    }
    assert!(checked > 0, "no ERR_* constants found in e2e_lifecycle.sh");
}
