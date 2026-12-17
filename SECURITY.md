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
