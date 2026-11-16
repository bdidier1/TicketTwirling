import { defineStore } from "pinia";
import { eventsApi } from "../api/events";

const CURRENT_KEY = "pos_current_event";

export const useEventStore = defineStore("event", {
  state: () => ({
    events: [],
    currentEventId: Number(localStorage.getItem(CURRENT_KEY)) || null,
    loaded: false,
  }),
  getters: {
    currentEvent(state) {
      return state.events.find((e) => e.id === state.currentEventId) || null;
    },
  },
  actions: {
    async load() {
      const { data } = await eventsApi.list();
      this.events = data;
      // Si l'événement courant n'existe plus, on prend le premier disponible.
      if (!this.events.some((e) => e.id === this.currentEventId)) {
        this.setCurrent(this.events[0]?.id ?? null);
      }
      this.loaded = true;
      return data;
    },
    setCurrent(eventId) {
      this.currentEventId = eventId;
      if (eventId) localStorage.setItem(CURRENT_KEY, String(eventId));
      else localStorage.removeItem(CURRENT_KEY);
    },
    async create(payload) {
      const { data } = await eventsApi.create(payload);
      await this.load();
      this.setCurrent(data.id);
      return data;
    },
    async update(id, payload) {
      await eventsApi.update(id, payload);
      await this.load();
    },
    async remove(id) {
      await eventsApi.remove(id);
      if (this.currentEventId === id) this.setCurrent(null);
      await this.load();
    },
    // Vide tout (au changement de compte) pour ne pas mélanger les boutiques.
    reset() {
      this.events = [];
      this.currentEventId = null;
      this.loaded = false;
      localStorage.removeItem(CURRENT_KEY);
    },
  },
});
