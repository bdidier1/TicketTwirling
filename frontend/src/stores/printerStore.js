import { defineStore } from "pinia";
import { printerApi } from "../api/printer";

// Configuration d'impression PROPRE AU COMPTE (stockée côté serveur).
// Elle suit l'utilisateur partout : PC, adresse IP, téléphone.
const DEFAULT = {
  printer_name: "",
  auto_print: false,
  connection_mode: "usb",
  printer_ip: "",
  printer_port: "8008",
  device_id: "local_printer",
};

export const usePrinterStore = defineStore("printer", {
  state: () => ({
    config: { ...DEFAULT },
    loaded: false,
  }),
  getters: {
    printerName: (state) => state.config.printer_name || "",
    autoPrint: (state) => Boolean(state.config.auto_print),
  },
  actions: {
    async load() {
      try {
        const { data } = await printerApi.getConfig();
        this.config = { ...DEFAULT, ...data };
        this.loaded = true;
      } catch {
        this.config = { ...DEFAULT };
      }
      return this.config;
    },
    async save(config) {
      const { data } = await printerApi.saveConfig(config);
      this.config = { ...DEFAULT, ...data };
      return this.config;
    },
    reset() {
      this.config = { ...DEFAULT };
      this.loaded = false;
    },
  },
});
