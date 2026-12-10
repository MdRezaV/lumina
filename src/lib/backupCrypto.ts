import type { BackupBundle } from "@/types/lumina";

interface PlainEnvelope {
  format: "lumina-backup-v1";
  encrypted: false;
  bundle: BackupBundle;
}

interface EncryptedEnvelope {
  format: "lumina-backup-v1";
  encrypted: true;
  salt: string;
  iv: string;
  ciphertext: string;
}

type BackupEnvelope = PlainEnvelope | EncryptedEnvelope;

function toBase64(bytes: Uint8Array): string {
  let binary = "";
  for (let i = 0; i < bytes.length; i += 1) {
    binary += String.fromCharCode(bytes[i]);
  }
  return btoa(binary);
}

function fromBase64(b64: string): Uint8Array {
  if (typeof b64 !== "string" || b64.length === 0) {
    throw new Error("Not base64.");
  }
  const binary = atob(b64);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i++) {
    out[i] = binary.charCodeAt(i);
  }
  return out;
}

async function deriveAesKey(
  password: string,
  salt: Uint8Array,
  usage: KeyUsage[]
): Promise<CryptoKey> {
  const enc = new TextEncoder();
  const baseKey = await crypto.subtle.importKey(
    "raw",
    enc.encode(password),
    "PBKDF2",
    false,
    ["deriveKey"]
  );
  return crypto.subtle.deriveKey(
    {
      name: "PBKDF2",
      salt: salt as unknown as BufferSource,
      iterations: 600_000,
      hash: "SHA-256",
    },
    baseKey,
    { name: "AES-GCM", length: 256 },
    false,
    usage
  );
}

/** Whether a bundle has the shape the rest of the app expects. */
function isBundle(value: unknown): value is BackupBundle {
  if (!value || typeof value !== "object") return false;
  const bundle = value as Partial<BackupBundle>;
  return (
    typeof bundle.version === "number" &&
    Array.isArray(bundle.profiles) &&
    Array.isArray(bundle.setups)
  );
}

export async function encryptBackupBundle(
  bundle: BackupBundle,
  password: string
): Promise<string> {
  const trimmed = password.trim();
  if (!trimmed) {
    const plain: PlainEnvelope = {
      format: "lumina-backup-v1",
      encrypted: false,
      bundle,
    };
    return JSON.stringify(plain, null, 2);
  }
  const salt = crypto.getRandomValues(new Uint8Array(16));
  const iv = crypto.getRandomValues(new Uint8Array(12));
  const key = await deriveAesKey(trimmed, salt, ["encrypt"]);
  const plaintext = new TextEncoder().encode(JSON.stringify(bundle));
  const encryptedBuf = await crypto.subtle.encrypt(
    { name: "AES-GCM", iv: iv as unknown as BufferSource },
    key,
    plaintext
  );
  const env: EncryptedEnvelope = {
    format: "lumina-backup-v1",
    encrypted: true,
    salt: toBase64(salt),
    iv: toBase64(iv),
    ciphertext: toBase64(new Uint8Array(encryptedBuf)),
  };
  return JSON.stringify(env, null, 2);
}

export async function decryptBackupBundle(
  rawText: string,
  password: string
): Promise<BackupBundle> {
  let parsed: unknown;
  try {
    parsed = JSON.parse(rawText);
  } catch {
    throw new Error("This file is not a Lumina backup.");
  }
  if (!parsed || typeof parsed !== "object") {
    throw new Error("This file is not a Lumina backup.");
  }
  const envelope = parsed as Partial<BackupEnvelope>;
  if (envelope.format !== "lumina-backup-v1") {
    throw new Error("Unrecognized .lumina backup format");
  }
  if (!envelope.encrypted) {
    const bundle = (envelope as PlainEnvelope).bundle;
    if (!isBundle(bundle)) {
      throw new Error("This backup has no settings in it.");
    }
    return bundle;
  }
  const trimmed = password.trim();
  if (!trimmed) {
    throw new Error("This backup is encrypted. Enter its passphrase first.");
  }
  const encrypted = envelope as EncryptedEnvelope;
  let salt: Uint8Array;
  let iv: Uint8Array;
  let ciphertext: Uint8Array;
  try {
    salt = fromBase64(encrypted.salt);
    iv = fromBase64(encrypted.iv);
    ciphertext = fromBase64(encrypted.ciphertext);
  } catch {
    throw new Error("This backup file is damaged.");
  }
  const key = await deriveAesKey(trimmed, salt, ["decrypt"]);
  let plainBuf: ArrayBuffer;
  try {
    plainBuf = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv: iv as unknown as BufferSource },
      key,
      ciphertext as unknown as BufferSource
    );
  } catch {
    throw new Error("Wrong passphrase or corrupted backup file.");
  }
  const jsonText = new TextDecoder().decode(plainBuf);
  let bundle: unknown;
  try {
    bundle = JSON.parse(jsonText);
  } catch {
    throw new Error("Wrong passphrase or corrupted backup file.");
  }
  if (!isBundle(bundle)) {
    throw new Error("This backup has no settings in it.");
  }
  return bundle;
}
