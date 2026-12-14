// Enregistrement de la voix pour la saisie vocale (bêta).
//
// - Micro en mono, nettoyé par le navigateur (écho, bruit, volume).
// - S'arrête uniquement quand la personne clique « J'ai fini » (jamais tout
//   seul, même pendant un silence). Seule sécurité : 2 minutes au maximum.
// - Silences du début et de la fin retirés, son ramené à 16 kHz : envoi léger,
//   donc analyse plus rapide.
// - Rendu : fichier WAV en base64 (format lu directement par Gemini).

const TARGET_RATE = 16000;
// Limite du serveur (enregistrement de 2 minutes au plus).
const MAX_MS = 115000;
const MARGIN_S = 0.25;

export function voiceSupported() {
  return Boolean(navigator.mediaDevices?.getUserMedia && (window.AudioContext || window.webkitAudioContext));
}

/**
 * Démarre l'enregistrement.
 * @param {{ onLevel?: (level: number) => void, onAutoStop?: () => void }} handlers
 *   onAutoStop : appelé seulement si la limite de 2 minutes est atteinte.
 * @returns {Promise<{ stop: () => Promise<{ base64: string, seconds: number, heard: boolean }>, cancel: () => void }>}
 */
export async function startRecording({ onLevel, onAutoStop } = {}) {
  let stream;
  try {
    stream = await navigator.mediaDevices.getUserMedia({
      audio: { channelCount: 1, echoCancellation: true, noiseSuppression: true, autoGainControl: true },
    });
  } catch (e) {
    const name = e?.name || "";
    if (name === "NotAllowedError" || name === "SecurityError")
      throw new Error("Accès au micro refusé. Autorisez le micro pour TicketTwirling, puis réessayez.");
    if (name === "NotFoundError") throw new Error("Aucun micro détecté sur ce PC.");
    throw new Error("Micro indisponible : " + (e?.message || name));
  }

  const Ctx = window.AudioContext || window.webkitAudioContext;
  const ctx = new Ctx();
  const source = ctx.createMediaStreamSource(stream);
  const proc = ctx.createScriptProcessor(2048, 1, 1);
  const chunks = [];
  const rate = ctx.sampleRate;
  const started = performance.now();

  let noiseFloor = 0.004;
  let calibrating = 0;
  let firstVoiceSample = null;
  let lastVoiceSample = null;
  let total = 0;
  let finished = false;
  let autoStopped = false;

  proc.onaudioprocess = (ev) => {
    if (finished) return;
    const input = ev.inputBuffer.getChannelData(0);
    chunks.push(new Float32Array(input));
    let sum = 0;
    for (let i = 0; i < input.length; i++) sum += input[i] * input[i];
    const rms = Math.sqrt(sum / input.length);
    const now = performance.now();

    // Bruit de fond mesuré pendant le premier quart de seconde.
    if (calibrating < 0.25 * rate) {
      noiseFloor = Math.max(noiseFloor, rms);
      calibrating += input.length;
    }
    const threshold = Math.max(0.012, noiseFloor * 2.5);
    if (rms > threshold) {
      if (firstVoiceSample === null) firstVoiceSample = total;
      lastVoiceSample = total + input.length;
    }
    total += input.length;
    onLevel?.(Math.min(1, rms / Math.max(threshold * 4, 0.08)));

    if (!autoStopped && now - started > MAX_MS) {
      autoStopped = true;
      onAutoStop?.();
    }
  };
  source.connect(proc);
  proc.connect(ctx.destination);

  function release() {
    finished = true;
    try { proc.disconnect(); source.disconnect(); } catch { /* déjà libéré */ }
    stream.getTracks().forEach((t) => t.stop());
    ctx.close().catch(() => {});
  }

  return {
    cancel: release,
    async stop() {
      release();
      const heard = firstVoiceSample !== null;
      const all = new Float32Array(total);
      let off = 0;
      for (const c of chunks) { all.set(c, off); off += c.length; }
      // Garde la parole (avec une petite marge), retire les silences autour.
      const margin = Math.round(MARGIN_S * rate);
      const from = heard ? Math.max(0, firstVoiceSample - margin) : 0;
      const to = heard ? Math.min(total, lastVoiceSample + margin) : total;
      const pcm = downsample(all.subarray(from, to), rate, TARGET_RATE);
      return { base64: wavBase64(pcm, TARGET_RATE), seconds: pcm.length / TARGET_RATE, heard };
    },
  };
}

function downsample(data, from, to) {
  if (from === to) return data;
  const ratio = from / to;
  const out = new Float32Array(Math.floor(data.length / ratio));
  for (let i = 0; i < out.length; i++) {
    // Moyenne des échantillons couverts (évite les sons métalliques).
    const start = Math.floor(i * ratio);
    const end = Math.min(data.length, Math.floor((i + 1) * ratio));
    let sum = 0;
    for (let j = start; j < end; j++) sum += data[j];
    out[i] = sum / Math.max(1, end - start);
  }
  return out;
}

function wavBase64(samples, rate) {
  const buffer = new ArrayBuffer(44 + samples.length * 2);
  const v = new DataView(buffer);
  const str = (o, s) => { for (let i = 0; i < s.length; i++) v.setUint8(o + i, s.charCodeAt(i)); };
  str(0, "RIFF");
  v.setUint32(4, 36 + samples.length * 2, true);
  str(8, "WAVE");
  str(12, "fmt ");
  v.setUint32(16, 16, true);
  v.setUint16(20, 1, true); // PCM
  v.setUint16(22, 1, true); // mono
  v.setUint32(24, rate, true);
  v.setUint32(28, rate * 2, true);
  v.setUint16(32, 2, true);
  v.setUint16(34, 16, true);
  str(36, "data");
  v.setUint32(40, samples.length * 2, true);
  let o = 44;
  for (let i = 0; i < samples.length; i++, o += 2) {
    const s = Math.max(-1, Math.min(1, samples[i]));
    v.setInt16(o, s < 0 ? s * 0x8000 : s * 0x7fff, true);
  }
  const bytes = new Uint8Array(buffer);
  let bin = "";
  for (let i = 0; i < bytes.length; i += 0x8000) bin += String.fromCharCode.apply(null, bytes.subarray(i, i + 0x8000));
  return btoa(bin);
}
