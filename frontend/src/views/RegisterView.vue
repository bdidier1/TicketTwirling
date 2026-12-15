<template>
  <div class="login-wrap">
    <div class="login-card">
      <div class="login-head">
        <img src="../assets/twirling-logo.png" alt="Logo" class="login-logo" />
        <h1>Créer un compte administrateur</h1>
        <p>Vous gérerez vos événements et vos caissiers</p>
      </div>

      <div v-if="!registerOpen" class="closed-box">
        <p>
          Les inscriptions sont fermées : un administrateur existe déjà.
          Demandez-lui de vous créer un compte (Paramètres, Caissiers).
        </p>
        <RouterLink to="/login"><button class="btn-success" style="width:100%">Retour à la connexion</button></RouterLink>
      </div>

      <form v-else @submit.prevent="submit">
        <label for="reg-user">Pseudo</label>
        <input
          id="reg-user"
          v-model.trim="username"
          autocomplete="username"
          autocapitalize="none"
          autocorrect="off"
          spellcheck="false"
          placeholder="Choisissez un identifiant"
          autofocus
          @keydown.enter.prevent="focusField('reg-pass')"
        />

        <label for="reg-pass" style="margin-top: 0.9rem">Mot de passe</label>
        <div class="pass-wrap">
          <input
            id="reg-pass"
            v-model="password"
            :type="showPassword ? 'text' : 'password'"
            autocomplete="new-password"
            autocapitalize="none"
            autocorrect="off"
            spellcheck="false"
            placeholder="Au moins 8 caractères"
            @keydown.enter.prevent="focusField('reg-pass2')"
          />
          <button type="button" class="pass-toggle" @click="showPassword = !showPassword">
            <v-icon size="20">{{ showPassword ? 'mdi-eye-off' : 'mdi-eye' }}</v-icon>
          </button>
        </div>

        <label for="reg-pass2" style="margin-top: 0.9rem">Confirmer le mot de passe</label>
        <input
          id="reg-pass2"
          v-model="password2"
          :type="showPassword ? 'text' : 'password'"
          autocomplete="new-password"
          autocapitalize="none"
          autocorrect="off"
          spellcheck="false"
          placeholder="Retapez le mot de passe"
        />

        <div v-if="error" class="login-error">
          <v-icon size="16">mdi-alert-circle</v-icon>
          {{ error }}
        </div>

        <button type="submit" class="btn-success login-btn" :disabled="busy">
          <v-icon size="18">{{ busy ? 'mdi-loading mdi-spin' : 'mdi-account-plus' }}</v-icon>
          {{ busy ? 'Création…' : 'Créer mon compte' }}
        </button>
      </form>

      <p class="login-switch">
        Déjà un compte ?
        <RouterLink to="/login">Se connecter</RouterLink>
      </p>
    </div>
  </div>
</template>

<script setup>
import { onMounted, ref } from "vue";
import { RouterLink, useRouter } from "vue-router";
import { useAuthStore } from "../stores/authStore";
import { authApi } from "../api/auth";

const registerOpen = ref(true);
onMounted(async () => {
  try {
    registerOpen.value = !!(await authApi.setup()).data.register_open;
  } catch {
    /* serveur injoignable : le formulaire affichera l'erreur */
  }
});

const auth = useAuthStore();
const router = useRouter();

const username = ref("");
const password = ref("");
const password2 = ref("");
const error = ref("");
const busy = ref(false);
const showPassword = ref(false);

// Entrée dans un champ : on passe au suivant (Entrée sur le dernier crée le compte).
function focusField(id) {
  document.getElementById(id)?.focus();
}

async function submit() {
  error.value = "";
  if (username.value.trim().length < 3) {
    error.value = "Le pseudo doit faire au moins 3 caractères.";
    return;
  }
  if (password.value.length < 8) {
    error.value = "Le mot de passe doit faire au moins 8 caractères.";
    return;
  }
  if (password.value !== password2.value) {
    error.value = "Les deux mots de passe ne correspondent pas.";
    return;
  }
  busy.value = true;
  try {
    await auth.register(username.value.trim(), password.value);
    router.replace("/checkout");
  } catch (err) {
    if (err?.response) error.value = err.response.data?.detail || "Création impossible.";
    else error.value = "Impossible de joindre le serveur. Vérifiez le Wi-Fi.";
  } finally {
    busy.value = false;
  }
}
</script>

<style scoped>
.closed-box p { color: #555; line-height: 1.5; margin: 0 0 1rem; }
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
  max-width: 400px;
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
  width: 56px;
  height: 56px;
  object-fit: contain;
  border-radius: 8px;
}

.login-head h1 {
  font-size: 1.1rem;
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
