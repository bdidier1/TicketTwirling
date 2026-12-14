import { onBeforeUnmount, ref } from "vue";
import { startRecording } from "./voiceRecorder";

// Écoute puis analyse : `analyse(base64)` envoie l'enregistrement au serveur.
export function useVoiceCapture(analyse) {
  const phase = ref("idle"); // idle | listening | analysing
  const level = ref(0);
  const elapsed = ref(0);
  const seconds = ref(0);
  const error = ref("");
  let rec = null;
  let timer = null;

  async function listen() {
    error.value = "";
    level.value = 0;
    try {
      rec = await startRecording({
        onLevel: (l) => { level.value = l; },
        onAutoStop: () => finish(),
      });
      phase.value = "listening";
    } catch (e) {
      phase.value = "idle";
      error.value = e.message;
    }
  }

  async function finish() {
    if (!rec || phase.value !== "listening") return;
    const r = rec;
    rec = null;
    const audio = await r.stop();
    if (!audio.heard || audio.seconds < 0.3) {
      phase.value = "idle";
      error.value = "Je n'ai rien entendu. Vérifiez le micro et parlez un peu plus fort.";
      return;
    }
    seconds.value = audio.seconds;
    phase.value = "analysing";
    const t0 = performance.now();
    elapsed.value = 0;
    timer = setInterval(() => { elapsed.value = performance.now() - t0; }, 100);
    try {
      await analyse(audio.base64);
    } catch (e) {
      error.value = e?.response?.data?.detail || (e?.response ? "Analyse impossible." : "Serveur injoignable.");
    } finally {
      clearInterval(timer);
      phase.value = "idle";
    }
  }

  function cancel() {
    rec?.cancel();
    rec = null;
    clearInterval(timer);
    phase.value = "idle";
  }

  onBeforeUnmount(cancel);
  return { phase, level, elapsed, seconds, error, listen, finish, cancel };
}
