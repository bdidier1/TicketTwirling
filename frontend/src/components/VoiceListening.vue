<template>
  <!-- Écoute en cours / analyse : commun aux deux saisies vocales. -->
  <div class="voice-listen">
    <template v-if="phase === 'listening'">
      <div class="mic" :style="{ '--lvl': level }">
        <v-icon size="40" color="white">mdi-microphone</v-icon>
      </div>
      <p class="title">Je vous écoute…</p>
      <p class="hint">{{ hint }}</p>
      <p class="small">Prenez votre temps, puis cliquez « J'ai fini ».</p>
      <div class="actions">
        <button class="secondary" @click="$emit('cancel')">Annuler</button>
        <button class="btn-success" @click="$emit('finish')">
          <v-icon size="16">mdi-check</v-icon> J'ai fini
        </button>
      </div>
    </template>
    <template v-else-if="phase === 'analysing'">
      <v-progress-circular indeterminate color="success" size="56" width="5" />
      <p class="title">Analyse… {{ (elapsed / 1000).toFixed(1) }} s</p>
      <p class="small">Enregistrement de {{ seconds.toFixed(1) }} s</p>
    </template>
  </div>
</template>

<script setup>
defineProps({
  phase: { type: String, required: true },
  level: { type: Number, default: 0 },
  elapsed: { type: Number, default: 0 },
  seconds: { type: Number, default: 0 },
  hint: { type: String, default: "" },
});
defineEmits(["finish", "cancel"]);
</script>

<style scoped>
.voice-listen {
  display: flex;
  flex-direction: column;
  align-items: center;
  text-align: center;
  padding: 1.25rem 0.5rem;
  gap: 0.35rem;
}
.mic {
  width: 84px;
  height: 84px;
  border-radius: 50%;
  background: #2f9e44;
  display: flex;
  align-items: center;
  justify-content: center;
  /* Le halo suit le volume de la voix. */
  box-shadow: 0 0 0 calc(6px + var(--lvl) * 26px) rgba(47, 158, 68, 0.18);
  transition: box-shadow 0.08s linear;
  margin-bottom: 0.6rem;
}
.title {
  font-weight: 700;
  font-size: 1.05rem;
  margin: 0.4rem 0 0;
}
.hint {
  color: #555;
  margin: 0;
  max-width: 440px;
}
.small {
  color: #888;
  font-size: 0.85rem;
  margin: 0;
}
.actions {
  display: flex;
  gap: 0.6rem;
  margin-top: 0.9rem;
}
.actions button {
  display: flex;
  align-items: center;
  gap: 0.35rem;
}
</style>
