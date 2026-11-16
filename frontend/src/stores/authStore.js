import { defineStore } from "pinia";
import { authApi } from "../api/auth";
import { getToken, setToken } from "../api/http";

export const useAuthStore = defineStore("auth", {
  state: () => ({
    token: getToken(),
    username: localStorage.getItem("pos_auth_user") || "",
    role: localStorage.getItem("pos_auth_role") || "admin",
  }),
  getters: {
    isAuthenticated: (state) => Boolean(state.token),
    isAdmin: (state) => state.role === "admin",
  },
  actions: {
    _setSession(data) {
      this.token = data.access_token;
      this.username = data.username;
      this.role = data.role || "admin";
      setToken(data.access_token);
      localStorage.setItem("pos_auth_user", data.username);
      localStorage.setItem("pos_auth_role", this.role);
    },
    async login(username, password) {
      const { data } = await authApi.login(username, password);
      this._setSession(data);
    },
    async register(username, password) {
      const { data } = await authApi.register(username, password);
      this._setSession(data);
    },
    logout() {
      this.token = "";
      this.username = "";
      this.role = "admin";
      setToken("");
      localStorage.removeItem("pos_auth_user");
      localStorage.removeItem("pos_auth_role");
    },
    // Vérifie au démarrage que le jeton stocké est encore valide.
    async verify() {
      if (!this.token) return false;
      try {
        const { data } = await authApi.me();
        this.username = data.username;
        this.role = data.role || "admin";
        localStorage.setItem("pos_auth_role", this.role);
        return true;
      } catch {
        this.logout();
        return false;
      }
    },
  },
});
