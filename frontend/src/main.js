import { createApp } from "vue";
import { createPinia } from "pinia";
import { createVuetify } from "vuetify";
// Les composants Vuetify sont importés à la demande (vite-plugin-vuetify) :
// seuls ceux réellement utilisés sont inclus dans l'interface construite.
import "vuetify/styles";

import { icons } from "./plugins/icons";
import App from "./App.vue";
import router from "./router";
import "./style.css";

const vuetify = createVuetify({
  icons,
  theme: {
    defaultTheme: "light",
    themes: {
      light: {
        dark: false,
        colors: {
          primary: "#000000",
          "primary-darken-1": "#222222",
          secondary: "#2e2e2e",
          background: "#ffffff",
          surface: "#ffffff",
          error: "#b00020",
          success: "#2f9e44",
          warning: "#c89500",
          info: "#008f8c",
        },
      },
    },
  },
});

const app = createApp(App);
app.use(createPinia());
app.use(router);
app.use(vuetify);
app.mount("#app");
