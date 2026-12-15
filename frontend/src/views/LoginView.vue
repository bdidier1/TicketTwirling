<template>
  <div class="login-wrap">
    <div class="login-card">
      <div class="login-head">
        <img src="../assets/twirling-logo.png" alt="Logo" class="login-logo" />
        <h1>Twirling Club Belfortain</h1>
        <p>Connexion au point de vente</p>
      </div>

      <form @submit.prevent="submit">
        <label for="login-user">Pseudo</label>
        <input
          id="login-user"
          v-model.trim="username"
          autocomplete="username"
          autocapitalize="none"
          autocorrect="off"
          spellcheck="false"
          placeholder="Votre identifiant"
          autofocus
          @keydown.enter.prevent="focusField('login-pass')"
        />

        <label for="login-pass" style="margin-top: 0.9rem">Mot de passe</label>
        <div class="pass-wrap">
          <input
            id="login-pass"
            v-model="password"
            :type="showPassword ? 'text' : 'password'"
            autocomplete="current-password"
            autocapitalize="none"
            autocorrect="off"
            spellcheck="false"
            placeholder="Votre mot de passe"
          />
          <button type="button" class="pass-toggle" :aria-label="showPassword ? 'Masquer' : 'Afficher'" @click="showPassword = !showPassword">
            <v-icon size="20">{{ showPassword ? 'mdi-eye-off' : 'mdi-eye' }}</v-icon>
          </button>
        </div>

        <div v-if="error" class="login-error">
          <v-icon size="16">mdi-alert-circle</v-icon>
          {{ error }}
        </div>

        <button type="submit" class="btn-success login-btn" :disabled="busy">
          <v-icon size="18">{{ busy ? 'mdi-loading mdi-spin' : 'mdi-login' }}</v-icon>
          {{ busy ? 'Connexion…' : 'Se connecter' }}
        </button>
      </form>

      <p v-if="registerOpen" class="login-switch">
        Pas encore de compte ?
        <RouterLink to="/register">Créer un compte admin</RouterLink>
      </p>
      <p v-else class="login-switch">
        Pas de compte ? Demandez à l'administrateur de vous en créer un.
      </p>
    </div>
  </div>
</template>

<script setup>
import { onMounted, ref } from "vue";
import { RouterLink, useRouter, useRoute } from "vue-router";
import { useAuthStore } from "../stores/authStore";
import { authApi } from "../api/auth";

// Le lien « Créer un compte » n'apparaît qu'avant le premier administrateur.
const registerOpen = ref(false);
onMounted(async () => {
  try {
    registerOpen.value = !!(await authApi.setup()).data.register_open;
  } catch {
    registerOpen.value = false;
  }
});

const auth = useAuthStore();
const router = useRouter();
const route = useRoute();

const username = ref("");
const password = ref("");
const error = ref("");
const busy = ref(false);
const showPassword = ref(false);

// Entrée dans le pseudo : on passe au mot de passe (Entrée y valide la connexion).
function focusField(id) {
  document.getElementById(id)?.focus();
}

async function submit() {
  error.value = "";
  if (!username.value.trim()) {
    error.value = "Saisissez votre pseudo.";
    return;
  }
  if (!password.value.trim()) {
    error.value = "Saisissez votre mot de passe.";
    return;
  }
  busy.value = true;
  try {
    // On nettoie les espaces parasites souvent ajoutés par les claviers mobiles.
    await auth.login(username.value.trim(), password.value.trim());
    const target = route.query.redirect || "/checkout";
    router.replace(String(target));
  } catch (err) {
    if (err?.response) {
      // Le serveur a répondu : ce sont les identifiants.
      error.value = err.response.data?.detail || "Identifiants incorrects.";
    } else {
      // Aucune réponse : problème de réseau / serveur injoignable.
      error.value = "Impossible de joindre le serveur. Vérifiez le Wi-Fi.";
    }
  } finally {
    busy.value = false;
  }
}
</script>

<style scoped>
.login-wrap {
  min-height: 100vh;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 1.5rem;
  background: #fafafa;
}

.login-card {
  width: 100%;
  max-width: 380px;
  background: #fff;
  border: 1px solid var(--border);
  border-radius: 12px;
  padding: 2rem 1.75rem;
  box-shadow: 0 16px 40px rgba(0, 0, 0, 0.08);
}

.login-head {
  text-align: center;
  margin-bottom: 1.5rem;
}

.login-logo {
  width: 64px;
  height: 64px;
  object-fit: contain;
  border-radius: 8px;
}

.login-head h1 {
  font-size: 1.15rem;
  margin: 0.75rem 0 0.2rem;
}

.login-head p {
  margin: 0;
  color: #666;
  font-size: 0.9rem;
}

.pass-wrap {
  position: relative;
}

.pass-wrap input {
  padding-right: 2.8rem;
}

.pass-toggle {
  position: absolute;
  right: 0.4rem;
  top: 50%;
  transform: translateY(-50%);
  background: transparent;
  border: none;
  min-height: unset;
  padding: 0.3rem;
  color: #666;
  cursor: pointer;
}

.login-btn {
  width: 100%;
  justify-content: center;
  margin-top: 1.25rem;
  min-height: 46px;
  font-size: 1rem;
}

.login-error {
  display: flex;
  align-items: center;
  gap: 0.4rem;
  margin-top: 0.9rem;
  padding: 0.6rem 0.8rem;
  background: #fff0f1;
  border: 1px solid #b00020;
  border-radius: 6px;
  color: #8e0018;
  font-size: 0.88rem;
  font-weight: 600;
}

.login-switch {
  text-align: center;
  margin: 1.25rem 0 0;
  font-size: 0.9rem;
  color: #555;
}

.login-switch a {
  font-weight: 700;
  color: #1971c2;
}
</style>
