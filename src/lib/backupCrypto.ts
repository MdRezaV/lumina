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
  const binary = atob(b64);
  const out = new Uint8Array(binary.length);
  for (let i = 0; i < binary.length; i += 1) {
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
      iterations: 200_000,
      hash: "SHA-256",
    },
    baseKey,
    { name: "AES-GCM", length: 256 },
    false,
    usage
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
  const parsed = JSON.parse(rawText) as BackupEnvelope;
  if (!parsed || parsed.format !== "lumina-backup-v1") {
    throw new Error("Unrecognized .lumina backup format");
  }
  if (!parsed.encrypted) {
    return parsed.bundle;
  }
  const trimmed = password.trim();
  if (!trimmed) {
    throw new Error("This backup is encrypted. Enter its passphrase first.");
  }
  const salt = fromBase64(parsed.salt);
  const iv = fromBase64(parsed.iv);
  const ciphertext = fromBase64(parsed.ciphertext);
  const key = await deriveAesKey(trimmed, salt, ["decrypt"]);
  try {
    const plainBuf = await crypto.subtle.decrypt(
      { name: "AES-GCM", iv: iv as unknown as BufferSource },
      key,
      ciphertext as unknown as BufferSource
    );
    const jsonText = new TextDecoder().decode(plainBuf);
    return JSON.parse(jsonText) as BackupBundle;
  } catch {
    throw new Error("Wrong passphrase or corrupted backup file.");
  }
}
