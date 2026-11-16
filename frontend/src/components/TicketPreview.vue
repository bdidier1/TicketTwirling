<template>
  <iframe
    ref="frame"
    class="ticket-frame"
    :srcdoc="doc"
    title="Aperçu du ticket"
    @load="resize"
  />
</template>

<script setup>
import { computed, ref } from "vue";
import { buildTicketDocument } from "../utils/ticketPrinter";

const props = defineProps({
  html: { type: String, default: "" },
});

const frame = ref(null);
const doc = computed(() => buildTicketDocument(props.html));

// Ajuste la hauteur de l'iframe au contenu réel du ticket.
function resize() {
  try {
    const body = frame.value?.contentDocument?.body;
    if (body) frame.value.style.height = `${body.scrollHeight + 8}px`;
  } catch {
    /* iframe pas encore prête, on ignore */
  }
}
</script>

<style scoped>
.ticket-frame {
  width: 302px; /* ≈ 80 mm à 96 dpi, largeur réelle du ticket */
  max-width: 100%; /* ne déborde jamais sur petit écran */
  min-height: 180px;
  border: 1px dashed #bbb;
  border-radius: 8px;
  background: #fff;
  box-shadow: 0 2px 10px rgba(0, 0, 0, 0.08);
  display: block;
}
</style>
