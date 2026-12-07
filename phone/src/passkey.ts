/**
 * Face ID / fingerprint for Wren on the phone: a passkey (WebAuthn) for the
 * relay's site. The phone makes it; Wren on the computer keeps its public key
 * and checks every unlock (src-tauri/src/remote/twofa.rs), so the page can't
 * skip it.
 */
import { b64, unb64 } from './protocol';

export const passkeysSupported = () => typeof PublicKeyCredential !== 'undefined' && !!navigator.credentials;

/** Whether this phone has Face ID / fingerprint / a screen lock WebAuthn can use. */
export async function platformAuthenticator(): Promise<boolean> {
  try {
    return passkeysSupported() && (await PublicKeyCredential.isUserVerifyingPlatformAuthenticatorAvailable());
  } catch {
    return false;
  }
}

const bytes = (b: ArrayBuffer | ArrayBufferView) => (b instanceof ArrayBuffer ? new Uint8Array(b) : new Uint8Array(b.buffer, b.byteOffset, b.byteLength));
const buf = (u: Uint8Array) => u.slice().buffer;

/** WebAuthn's error names, in plain words. */
function why(e: unknown): Error {
  const name = (e as { name?: string })?.name;
  if (name === 'NotAllowedError') return new Error('Face ID was cancelled or timed out. Try again.');
  if (name === 'InvalidStateError') return new Error('This phone already has a Wren passkey. Ask on the computer: Wren → Phone → Reset Face ID.');
  if (name === 'SecurityError') return new Error("This page's address can't use passkeys.");
  return e instanceof Error ? e : new Error(String(e));
}

export interface LockInfo {
  challenge: string;
  rp: string;
  user: string;
  name: string;
  host: string;
  cred: string | null;
  /** Coming back with the Wren id: any of this computer's phones' passkeys. */
  creds?: string[];
}

/** Makes the passkey. Returns what Wren checks: credential id, raw public key, clientDataJSON, authenticatorData. */
export async function registerPasskey(l: LockInfo) {
  let cred: PublicKeyCredential;
  try {
    cred = (await navigator.credentials.create({
      publicKey: {
        challenge: buf(unb64(l.challenge)),
        rp: { id: l.rp, name: 'Wren' },
        user: { id: buf(unb64(l.user)), name: `${l.name} · ${l.host}`, displayName: `Wren on ${l.host}` },
        pubKeyCredParams: [{ type: 'public-key', alg: -7 }],
        authenticatorSelection: { authenticatorAttachment: 'platform', residentKey: 'preferred', userVerification: 'required' },
        attestation: 'none',
        timeout: 60_000,
      },
    })) as PublicKeyCredential;
  } catch (e) {
    throw why(e);
  }
  const res = cred.response as AuthenticatorAttestationResponse;
  if (res.getPublicKeyAlgorithm?.() !== -7) throw new Error("This phone's passkey type isn't supported.");
  const spki = res.getPublicKey?.();
  if (!spki) throw new Error("This browser doesn't share the passkey's public key. Update it, or use the code.");
  // SPKI → raw 65-byte key, the form Wren keeps.
  const key = await crypto.subtle.importKey('spki', spki, { name: 'ECDSA', namedCurve: 'P-256' }, true, ['verify']);
  const raw = bytes(await crypto.subtle.exportKey('raw', key));
  return {
    cred: b64(bytes(cred.rawId)),
    pub: b64(raw),
    client: b64(bytes(res.clientDataJSON)),
    auth: b64(bytes(res.getAuthenticatorData())),
  };
}

/** One unlock with the passkey. */
export async function usePasskey(l: LockInfo) {
  let cred: PublicKeyCredential;
  try {
    cred = (await navigator.credentials.get({
      publicKey: {
        challenge: buf(unb64(l.challenge)),
        rpId: l.rp,
        allowCredentials: (l.cred ? [l.cred] : (l.creds ?? [])).map((c) => ({ type: 'public-key' as const, id: buf(unb64(c)) })),
        userVerification: 'required',
        timeout: 60_000,
      },
    })) as PublicKeyCredential;
  } catch (e) {
    throw why(e);
  }
  const res = cred.response as AuthenticatorAssertionResponse;
  return {
    cred: b64(bytes(cred.rawId)),
    client: b64(bytes(res.clientDataJSON)),
    auth: b64(bytes(res.authenticatorData)),
    sig: b64(bytes(res.signature)),
  };
}
