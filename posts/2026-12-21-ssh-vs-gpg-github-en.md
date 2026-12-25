+++
title = "SSH Keys vs. GPG Keys: What's the Difference, and Which Should You Use on GitHub?"
date = "2026-12-21"
description = "SSH keys authenticate identity; GPG keys sign commits. A practical breakdown for GitHub setup."
tags = ["git", "github", "security"]
draft = false
+++

# SSH Keys vs. GPG Keys: What's the Difference, and Which Should You Use on GitHub?

Two kinds of key pairs show up in every GitHub account setup: **SSH keys** and **GPG keys**. Both are asymmetric key pairs, both have public and private halves, and both live under "Settings → Keys". Yet they solve fundamentally different problems.

The short version:

> **An SSH key answers "who are you?" (authentication). A GPG key answers "did you really make this commit?" (signing).**

This article breaks down the cryptography and protocol mechanics behind each one, compares them, and gives a concrete recommendation based on GitHub's own documentation.

## TL;DR

| Goal | What you need |
| --- | --- |
| `git push` / `git pull` against GitHub | **SSH key** (or HTTPS + token) |
| Green **Verified** badge on commits | **SSH signing** (simplest; reuse your auth key) or **GPG signing** |
| Email signing/encryption, key expiration and revocation metadata | **GPG** |
| Organization-issued X.509 certificate signing | **S/MIME** (rarely relevant to individuals) |

## 1. The common foundation: asymmetric cryptography

Both systems are built on public-key cryptography. A key pair consists of:

- a **private key**, which never leaves your machine (ideally never leaves a hardware token);
- a **public key**, which is safe to publish and is what you upload to GitHub.

Anything signed or decrypted with the private key can be verified or encrypted with the public key. What differs is *what gets signed*, *by which protocol*, and *what the verifier concludes*.

In both systems, the public key uploaded to GitHub is not a secret. The private key is the credential. If it leaks, an attacker can impersonate you until the key is revoked.

## 2. SSH keys: authentication at the transport layer

### 2.1 What SSH authentication actually does

SSH (Secure Shell) is a transport and authentication protocol. When you run:

```bash
git clone git@github.com:user/repo.git
```

Git invokes `ssh`, which connects to `github.com:22`, performs a key exchange to establish an encrypted channel, and then authenticates the client using the `publickey` method. The client does **not** send the private key. Instead it sends a signature over session-specific data (including the session identifier), which can only be produced by the holder of the private key. GitHub's SSH frontend looks up the public key among the keys registered to GitHub accounts, verifies the signature, and if it matches, authenticates you as that account.

Key properties of this flow:

- The signature is over **ephemeral session data**, not over repository content. It authenticates a connection, not a commit.
- Authentication is per-account, not per-repository. Anyone who can use the key can act as you across every repository your account can write to.
- GitHub supports SSH over port 443 via `ssh.github.com` when outbound port 22 is blocked.

### 2.2 Key types

The recommended key type today is **Ed25519** (`ssh-ed25519`), an elliptic-curve signature scheme (Edwards25519) that is fast, compact, and resistant to several classes of implementation mistakes. RSA keys remain supported for compatibility; ECDSA is supported but generally not preferred because it is easy to misuse (nonce reuse leaks the private key). Hardware-backed keys (`sk-ssh-ed25519@openssh.com`, FIDO2 security keys) are also supported and enforce physical presence.

Generate a key:

```bash
ssh-keygen -t ed25519 -a 100 -C "you@example.com"
```

`-a 100` raises the number of KDF rounds used to encrypt the private key with your passphrase. The private key is written to `~/.ssh/id_ed25519` (mode `0600`), the public key to `~/.ssh/id_ed25519.pub`.

### 2.3 Using it with GitHub

```bash
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop" --type authentication
ssh -T git@github.com   # should print "Hi <user>! You've successfully authenticated..."
```

Alternatively, paste the `.pub` contents into GitHub → Settings → SSH and GPG keys. `ssh-agent` can cache the decrypted key so you enter the passphrase once per session:

```bash
eval "$(ssh-agent -s)"
ssh-add ~/.ssh/id_ed25519
```

If you prefer not to manage SSH keys at all, HTTPS with a personal access token (or the `gh` CLI credential helper, which stores the token in the system keyring) is equally supported by GitHub. The two approaches differ in credential transport, not in what they authorize.

### 2.4 Adding an SSH key to your account with the GitHub CLI

The `gh` CLI turns key registration into a single command—no browser required. The complete workflow:

```bash
# Confirm you are signed in
gh auth status

# Add the scopes needed to manage keys (skip if already granted)
gh auth refresh -h github.com -s admin:public_key -s admin:ssh_signing_key

# Generate a key (skip if you already have one)
ssh-keygen -t ed25519 -a 100 -C "you@example.com"

# Register it as an authentication key (--type defaults to authentication)
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop" --type authentication

# For SSH signing, register the same public key again as a signing key
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop (signing)" --type signing

# List keys; use the ID from the list to delete one
gh ssh-key list
gh ssh-key delete <KEY_ID> --yes

# Verify the connection
ssh -T git@github.com
```

Notes:

- `--type` accepts `authentication` (default) or `signing`; upload the same public key twice to use it for both.
- `gh ssh-key` requires the `admin:public_key` scope for authentication keys and `admin:ssh_signing_key` for signing keys; without them the command returns 404 and tells you to run `gh auth refresh` to grant them.
- `--title` is just a label for yourself, useful for telling machines apart in `gh ssh-key list`.

### 2.5 SSH keys can also sign (Sufficiently new Git)

Since Git 2.34, Git can create **SSH signatures** in the SSHSIG format (the same mechanism `ssh-keygen -Y sign` uses). GitHub verifies them, so an SSH key can serve double duty: authentication *and* commit signing. You simply upload the same public key a second time as a signing key:

```bash
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop (signing)" --type signing

git config --global gpg.format ssh
git config --global user.signingkey ~/.ssh/id_ed25519.pub
git config --global commit.gpgsign true
```

Note what the configuration does: `gpg.format` selects the signing backend (SSH instead of OpenPGP), `user.signingkey` points to the public key whose private half Git should use (via `ssh-agent` or the file next to it), and `commit.gpgsign` enables signing by default. For local verification you also need an `allowedSignersFile`:

```bash
echo "you@example.com $(cat ~/.ssh/id_ed25519.pub)" >> ~/.ssh/allowed_signers
git config --global gpg.ssh.allowedSignersFile ~/.ssh/allowed_signers
git log --show-signature -1
```

## 3. GPG keys: signing at the data layer

### 3.1 What OpenPGP does

GPG implements OpenPGP (RFC 4880, with the newer crypto-refresh work in RFC 9580). It defines a packet format for keys and signatures, a web-of-trust model, and a keyring stored under `~/.gnupg`. A GPG key is not just one key pair: a "primary" key (usually certify/sign only) plus one or more subkeys (typically encryption), each with its own creation time, expiration, and revocation state.

GPG can:

- sign arbitrary data (detached signatures, clearsigned documents);
- sign Git commits and tags via `git commit -S` / `commit.gpgsign`;
- encrypt and decrypt files and email;
- carry **expiration timestamps and revocation certificates** inside the key material, so a verifier learns that a key is no longer valid.

That last point is GPG's main practical advantage over SSH signing. A GPG signature can tell you "this key was valid when the signature was made but has since expired or been revoked." SSH keys have no built-in revocation or expiration metadata.

### 3.2 How Git signs with GPG

Git stores the signature in the commit object itself, in a `gpgsig` header (or `gpgsig-sha256` for SHA-256 repositories). The header contains an ASCII-armored OpenPGP signature over the commit's canonical header and message content. Verifying a signature requires the signer's public key: GitHub keeps the keys uploaded to accounts, and locally `git log --show-signature` consults your GnuPG keyring.

### 3.3 Setup

```bash
# Generate a key interactively (RSA 4096 or Ed25519 via ECC)
gpg --full-generate-key

# Find the key ID / fingerprint
gpg --list-secret-keys --keyid-format=long

# Export the public key and register it with GitHub
gpg --armor --export <KEY_ID> > gpg-pubkey.asc
gh gpg-key add gpg-pubkey.asc --title "laptop"

# Tell Git to sign
git config --global user.signingkey <KEY_ID>
git config --global commit.gpgsign true
git config --global tag.gpgsign true   # optional: sign annotated tags too
```

If you use a GitHub `noreply` address, configure `user.email` accordingly and make sure the UID on the GPG key matches a verified email on your account; otherwise GitHub will mark the signature as unverified.

## 4. Side-by-side comparison

| | **SSH key** | **GPG key** |
| --- | --- | --- |
| Primary purpose | Transport authentication | Data signing / encryption |
| Used for `git push` / `pull` | Yes (over SSH remotes) | No |
| Used for commit/tag signing | Yes (Git ≥ 2.34, SSHSIG) | Yes (OpenPGP packet in commit object) |
| Key storage | `~/.ssh/`, `ssh-agent` | `~/.gnupg/`, `gpg-agent` |
| Key types | Ed25519, RSA, ECDSA, FIDO2 SK keys | RSA, ECC/Ed25519 (OpenPGP), smartcards |
| Expiration / revocation in signature | No | Yes |
| Multiple identities / UIDs | One comment string, effectively per-account | Multiple UIDs, subkeys, web of trust |
| Setup complexity | Low | Medium |
| Reusable for both auth and signing | Yes (upload twice) | No (signing only) |
| Hardware token support | Yes (FIDO2, SSH certs) | Yes (OpenPGP smartcards, YubiKey) |

## 5. What GitHub officially recommends

GitHub's documentation is explicit on both points:

1. **Connecting to repositories:** GitHub's "About SSH" page recommends SSH keys to connect and authenticate to GitHub "without supplying your username and personal access token at each visit." HTTPS with a PAT or `gh`'s credential helper is also fully supported.
2. **Signing commits:** from "About commit signature verification":

   > "For most individual users, GPG or SSH will be the best choice for signing commits. S/MIME signatures are usually required in the context of a larger organization. **SSH signatures are the simplest to generate. You can even upload your existing authentication key to GitHub to also use as a signing key.** Generating a GPG signing key is more involved than generating an SSH key, but GPG has features that SSH does not. A GPG key can expire or be revoked when no longer used."

So the practical recommendation for an individual developer is:

- **SSH key for authentication**;
- **the same SSH key as a signing key** if you want verified commits;
- **GPG only when** you need OpenPGP features (email, expiration/revocation semantics, smartcard/PGP ecosystem) or a policy requires it.

### 5.1 Verification details worth knowing

- GitHub verifies **GPG, SSH, and S/MIME** signatures; all are shown as *Verified*, *Partially verified* (in vigilant mode), or *Unverified*.
- Verification is **recorded persistently** per repository network. Once a commit is verified on push, it stays verified even if the key is later rotated or revoked; GitHub does not retroactively re-verify history.
- **Web UI commits are signed by GitHub automatically** using GitHub's web-flow GPG key. That proves the commit was created in the web UI, not that your local key signed it.
- **Rebase and merge** on a pull request rewrites commits, so signatures from the PR branch are not preserved/verified. Rebase locally and push if signatures matter.
- **Vigilant mode** makes unsigned commits show as *Unverified* for maintainers who enable it, and commits whose author and committer differ show as *Partially verified*.
- **Inactive SSH keys are deleted by GitHub after one year** of non-use. Periodic key hygiene is expected.
- SSH signing requires **Git 2.34+** locally; GPG signing has no such version floor.

## 6. Choosing a setup

### Option A — Minimal: authentication only

One Ed25519 key, used over SSH. Nothing else.

```bash
ssh-keygen -t ed25519 -a 100 -C "you@example.com"
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop"
ssh -T git@github.com
```

### Option B — Recommended for individuals: SSH auth + SSH signing

Reuse the same key and add it as a signing key (commands in §2.5). This is the least-effort way to get verified commits.

### Option C — GPG signing

Choose this when you want OpenPGP tooling, key expiration/revocation semantics, or integration with email or existing PGP workflows.

## 7. Common misconceptions

- **"Adding an SSH key gives me Verified commits."** No. By default SSH keys authenticate only; you must upload the key as a signing key and configure Git signing.
- **"SSH keys work with HTTPS remotes."** No. SSH keys apply to `git@github.com:...` or `ssh://` URLs; HTTPS remotes use a token.
- **"GPG is mandatory on GitHub."** No. GitHub accepts GPG, SSH, and S/MIME signatures.
- **"A signature proves authorship."** It proves possession of the signing key at signing time. If someone else can set `user.name` / `user.email`, that alone proves nothing; the cryptographic signature is the part that is hard to forge.
- **"Private keys only matter if someone hacks my laptop."** Keys in backups, dotfiles repos, or CI logs leak too. Use passphrases and revoke promptly.

## 8. Conclusion

SSH keys and GPG keys are not competitors; they live in different layers:

- **SSH key** — authenticate the transport, and optionally sign commits via SSHSIG;
- **SSH signing** — the lowest-friction path to verified commits for individuals;
- **GPG** — a full OpenPGP identity system, valuable for email, expiration/revocation, and organizational requirements.

Configure one SSH key for authentication, reuse it for signing if you care about the Verified badge, and reach for GPG only when its extra capabilities are actually needed.

## Appendix: Shell command reference (copy-paste)

### A. SSH authentication

```bash
# Generate an Ed25519 key (-a raises the private-key encryption KDF rounds)
ssh-keygen -t ed25519 -a 100 -C "you@example.com"

# Confirm you are signed in and add the scopes needed to manage keys
gh auth status
gh auth refresh -h github.com -s admin:public_key -s admin:ssh_signing_key

# Register it as an authentication key
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop" --type authentication

# Register it as a signing key (for SSH signing)
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop (signing)" --type signing

# Cache the passphrase with ssh-agent (optional)
eval "$(ssh-agent -s)"
ssh-add ~/.ssh/id_ed25519

# Test the connection
ssh -T git@github.com

# List / delete registered SSH keys
gh ssh-key list
gh ssh-key delete <KEY_ID> --yes
```

### B. SSH signing (Git ≥ 2.34)

```bash
# Register the same public key as a signing key
gh ssh-key add ~/.ssh/id_ed25519.pub --title "laptop (signing)" --type signing

# Global Git configuration
git config --global gpg.format ssh
git config --global user.signingkey ~/.ssh/id_ed25519.pub
git config --global commit.gpgsign true
git config --global tag.gpgsign true

# Allowed signers for local verification
echo "you@example.com $(cat ~/.ssh/id_ed25519.pub)" >> ~/.ssh/allowed_signers
git config --global gpg.ssh.allowedSignersFile ~/.ssh/allowed_signers

# Verify a signature
git log --show-signature -1
```

### C. GPG signing

```bash
# Generate a GPG key (interactive)
gpg --full-generate-key

# Find the key ID / fingerprint
gpg --list-secret-keys --keyid-format=long

# Export the public key and register it with GitHub
gpg --armor --export <KEY_ID> > gpg-pubkey.asc
gh gpg-key add gpg-pubkey.asc --title "laptop"
gh gpg-key list

# Global Git configuration
git config --global user.signingkey <KEY_ID>
git config --global commit.gpgsign true
git config --global tag.gpgsign true

# Verify a signature
git log --show-signature -1
```

### D. Test commit

```bash
# Create an empty commit and push; check for the Verified badge on GitHub
git commit --allow-empty -m "test: signed commit"
git push
```
