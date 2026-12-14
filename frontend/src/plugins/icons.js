import { h } from "vue";
import { aliases, mdi as mdiSvg } from "vuetify/iconsets/mdi-svg";
import paths from "virtual:mdi-icons";

// « mdi-cart » → dessin SVG de l'icône (seules les icônes utilisées sont incluses).
// « mdi-loading mdi-spin » : l'icône tourne (classe mdi-spin, voir style.css).
const mdi = {
  component: (props) => {
    const parts = String(props.icon || "").split(/\s+/);
    const spin = parts.includes("mdi-spin");
    const name = parts.find((p) => p !== "mdi-spin") || "";
    return h(mdiSvg.component, {
      ...props,
      icon: paths[name] ?? name,
      class: spin ? "mdi-spin" : undefined,
    });
  },
};

export const icons = { defaultSet: "mdi", aliases, sets: { mdi } };
