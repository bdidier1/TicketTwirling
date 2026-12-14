<template>
  <div>
    <!-- Onglets -->
    <div class="settings-tabs">
      <button :class="['tab-btn', { active: tab === 'config' }]" @click="tab = 'config'">
        <v-icon size="18">mdi-cog</v-icon>
        Configuration
      </button>
      <button :class="['tab-btn', { active: tab === 'events' }]" @click="tab = 'events'">
        <v-icon size="18">mdi-calendar-star</v-icon>
        Événements
      </button>
      <button :class="['tab-btn', { active: tab === 'account' }]" @click="tab = 'account'">
        <v-icon size="18">mdi-account</v-icon>
        Mon compte
      </button>
      <button v-if="auth.isAdmin" :class="['tab-btn', { active: tab === 'cashiers' }]" @click="tab = 'cashiers'">
        <v-icon size="18">mdi-account-multiple</v-icon>
        Caissiers
      </button>
      <button v-if="auth.isAdmin" :class="['tab-btn', { active: tab === 'logs' }]" @click="tab = 'logs'; loadLogs()">
        <v-icon size="18">mdi-history</v-icon>
        Journaux
      </button>
    </div>

    <!-- ════════════════ CONFIGURATION ════════════════ -->
    <div v-show="tab === 'config'" class="stack">
      <section class="panel">
        <h2 style="display:flex;align-items:center;gap:0.5rem;margin-top:0">
          <v-icon size="24">mdi-printer-pos</v-icon>
          Imprimante thermique
        </h2>

        <!-- Imprimante : liste déroulante des imprimantes connectées au PC -->
        <div style="margin-bottom:1.25rem">
          <label>Imprimante (branchée sur ce PC ou sur une autre caisse)</label>
          <div style="display:flex;gap:0.5rem;align-items:center;flex-wrap:wrap">
            <select v-model="settings.printerName" style="flex:1;min-width:220px">
              <option value="">— Choisir une imprimante —</option>
              <optgroup v-for="g in printerGroups" :key="g.key" :label="g.label">
                <option v-for="p in g.printers" :key="p.name" :value="p.name">
                  {{ p.name }}{{ p.offline ? ' — hors ligne' : '' }}
                </option>
              </optgroup>
            </select>
            <button class="secondary" :disabled="loadingPrinters" style="display:flex;align-items:center;gap:0.35rem" @click="loadPrinters">
              <v-icon size="16">{{ loadingPrinters ? 'mdi-loading mdi-spin' : 'mdi-refresh' }}</v-icon>
              Actualiser
            </button>
          </div>
          <small v-if="printers.length === 0 && !loadingPrinters" style="color:#b00020">
            Aucune imprimante détectée. Vérifiez qu'elle est branchée et allumée, puis Actualiser.
          </small>
          <small v-else style="color:#888">
            Le ticket est envoyé directement à cette imprimante, sans boîte de dialogue.
          </small>
        </div>

        <!-- Mode de connexion : le bouton sélectionné est encadré en vert -->
        <div style="display:flex;gap:0.75rem;flex-wrap:wrap;margin-bottom:1.25rem">
          <button
            :class="['mode-btn', { 'mode-selected': settings.connectionMode === 'usb' }]"
            @click="settings.connectionMode = 'usb'"
          >
            <v-icon size="16">mdi-usb-port</v-icon> USB (pilote Windows)
            <v-icon v-if="settings.connectionMode === 'usb'" size="16" color="#2f9e44">mdi-check-circle</v-icon>
          </button>
          <button
            :class="['mode-btn', { 'mode-selected': settings.connectionMode === 'network' }]"
            @click="settings.connectionMode = 'network'"
          >
            <v-icon size="16">mdi-ip-network</v-icon> Réseau (ePOS-Print)
            <v-icon v-if="settings.connectionMode === 'network'" size="16" color="#2f9e44">mdi-check-circle</v-icon>
          </button>
        </div>

        <!-- Champs réseau -->
        <div v-if="settings.connectionMode === 'network'" style="display:grid;grid-template-columns:1fr 140px 180px;gap:1rem;margin-bottom:1rem">
          <div>
            <label>Adresse IP</label>
            <input v-model="settings.printerIp" placeholder="192.168.1.100" />
          </div>
          <div>
            <label>Port</label>
            <input v-model="settings.printerPort" type="number" placeholder="8008" />
          </div>
          <div>
            <label>Device ID</label>
            <input v-model="settings.deviceId" placeholder="local_printer" />
          </div>
        </div>

        <!-- Impression auto -->
        <label class="switch-row">
          <input v-model="settings.autoPrint" type="checkbox" />
          <span>
            <strong>Impression automatique à chaque commande</strong><br />
            <small style="color:#555">Le ticket part dès la validation. En USB, lancez Chrome avec <code>--kiosk-printing</code> pour supprimer la boîte de dialogue.</small>
          </span>
        </label>

        <!-- Actions -->
        <div style="display:flex;gap:0.75rem;flex-wrap:wrap;margin-top:1rem">
          <button style="display:flex;align-items:center;gap:0.4rem" @click="saveSettings">
            <v-icon size="16">mdi-content-save</v-icon> Sauvegarder
          </button>
          <button v-if="settings.connectionMode === 'network'" class="secondary" :disabled="!settings.printerIp || testingConnection" @click="testConnection">
            <v-icon size="16">mdi-wifi</v-icon> {{ testingConnection ? 'Test…' : 'Tester la connexion' }}
          </button>
          <button class="secondary" :disabled="(settings.connectionMode === 'network' && !settings.printerIp) || testingPrint" @click="testPrint">
            <v-icon size="16">mdi-printer</v-icon> {{ testingPrint ? 'Impression…' : 'Imprimer un test' }}
          </button>
        </div>

        <div v-if="connectionStatus" :style="statusStyle" style="margin-top:1rem">
          <v-icon size="18">{{ connectionStatus.ok ? 'mdi-check-circle' : 'mdi-alert-circle' }}</v-icon>
          {{ connectionStatus.message }}
        </div>
        <div v-if="saved" style="margin-top:1rem;color:#1d6f2c;font-weight:600;display:flex;align-items:center;gap:0.4rem">
          <v-icon size="16">mdi-check-circle</v-icon> Paramètres sauvegardés
        </div>
      </section>

      <!-- Saisie vocale (bêta) : clé Gemini, gardée sur la caisse principale -->
      <section v-if="auth.isAdmin" class="panel">
        <h2 style="display:flex;align-items:center;gap:0.5rem;margin-top:0">
          <v-icon size="20">mdi-microphone</v-icon>
          Saisie vocale
          <span class="beta-badge">bêta</span>
        </h2>
        <p style="margin-top:0;color:#555">
          Les boutons « Ajouter en vocal » et « Vocal » de la caisse utilisent Gemini (Google), gratuit.
          Il faut une connexion Internet et une clé gratuite à créer sur
          <strong>aistudio.google.com/apikey</strong>. La clé reste sur la caisse principale.
        </p>
        <p style="display:flex;align-items:center;gap:0.4rem;font-weight:600">
          <template v-if="voiceStatus === null">Vérification…</template>
          <template v-else-if="voiceStatus.configured">
            <v-icon color="success" size="18">mdi-check-circle</v-icon>
            Activée {{ voiceStatus.source === 'environnement' ? '(clé trouvée sur ce PC : variable GEMINI_API_KEY)' : '(clé enregistrée)' }}
          </template>
          <template v-else>
            <v-icon color="warning" size="18">mdi-alert-circle</v-icon>
            Pas encore configurée
          </template>
        </p>
        <div style="display:flex;gap:0.5rem;flex-wrap:wrap">
          <input
            v-model="voiceKey"
            type="password"
            autocomplete="off"
            placeholder="Coller la clé Gemini (AIza…)"
            style="flex:1;min-width:220px"
          />
          <button class="btn-success" :disabled="!voiceKey.trim() || voiceBusy" @click="saveVoiceKey(voiceKey)">Enregistrer</button>
          <button
            v-if="voiceStatus?.source === 'parametres'"
            class="secondary"
            :disabled="voiceBusy"
            @click="saveVoiceKey('')"
          >Retirer la clé</button>
        </div>
        <p v-if="voiceMessage" :style="{ color: voiceError ? '#b00020' : '#1d6f2c', fontWeight: 600, marginBottom: 0 }">{{ voiceMessage }}</p>
      </section>

      <!-- Accès téléphone par QR code -->
      <section class="panel">
        <h2 style="display:flex;align-items:center;gap:0.5rem;margin-top:0">
          <v-icon size="20">mdi-cellphone-link</v-icon>
          Ouvrir sur téléphone (QR code)
        </h2>
        <p style="color:#555;margin:0 0 1rem;font-size:0.93rem">
          Scannez ce QR code avec l'appareil photo d'un téléphone <strong>connecté au même Wi-Fi</strong>
          que ce PC : l'application s'ouvre directement.
        </p>

        <div v-if="access" style="display:flex;gap:1.25rem;align-items:center;flex-wrap:wrap">
          <img :src="access.qr_png" alt="QR code accès téléphone" class="qr-img" />
          <div>
            <div style="font-weight:700;margin-bottom:0.25rem">Adresse :</div>
            <a :href="access.url" style="font-size:1.05rem;font-weight:700;color:#1971c2;word-break:break-all">{{ access.url }}</a>
            <div style="color:#888;font-size:0.85rem;margin-top:0.5rem">
              Si le téléphone ne se connecte pas, autorisez le port dans le pare-feu Windows.
            </div>
            <button class="secondary" style="margin-top:0.75rem;display:flex;align-items:center;gap:0.35rem" @click="loadAccess">
              <v-icon size="15">mdi-refresh</v-icon> Actualiser
            </button>
          </div>
        </div>
        <p v-else style="color:#888">Génération du QR code…</p>
      </section>
    </div>

    <!-- ════════════════ ÉVÉNEMENTS ════════════════ -->
    <div v-show="tab === 'events'" class="stack">
      <section class="panel">
        <div class="top-actions" style="margin-bottom:1rem">
          <h2 style="display:flex;align-items:center;gap:0.5rem;margin:0">
            <v-icon size="22">mdi-calendar-star</v-icon>
            Événements
          </h2>
          <button class="btn-success" style="display:flex;align-items:center;gap:0.4rem" @click="openNewEvent">
            <v-icon size="16">mdi-plus</v-icon> Nouvel événement
          </button>
        </div>

        <p v-if="eventStore.events.length === 0" style="color:#888">Aucun événement. Créez-en un pour commencer à vendre.</p>

        <div class="events-grid">
          <div
            v-for="ev in eventStore.events"
            :key="ev.id"
            class="event-card"
            :class="{ 'event-current': ev.id === eventStore.currentEventId }"
          >
            <div class="event-card-head">
              <img v-if="ev.logo_url" :src="resolveImageUrl(ev.logo_url)" class="event-logo" alt="" />
              <div v-else class="event-logo-ph"><v-icon size="20" style="color:#bbb">mdi-image-off</v-icon></div>
              <div style="min-width:0">
                <div class="event-name">{{ ev.name }}</div>
                <div class="event-meta">{{ ev.products_count }} produit(s)</div>
              </div>
            </div>
            <div class="event-actions">
              <button
                :class="ev.id === eventStore.currentEventId ? 'btn-success' : 'secondary'"
                @click="eventStore.setCurrent(ev.id)"
              >
                <v-icon size="14">{{ ev.id === eventStore.currentEventId ? 'mdi-check' : 'mdi-cursor-default-click' }}</v-icon>
                {{ ev.id === eventStore.currentEventId ? 'Sélectionné' : 'Sélectionner' }}
              </button>
              <button class="btn-warning" @click="openEditEvent(ev)"><v-icon size="14">mdi-pencil</v-icon> Modifier</button>
              <button class="btn-danger" @click="promptDeleteEvent(ev)"><v-icon size="14">mdi-trash-can</v-icon></button>
            </div>
          </div>
        </div>
      </section>
    </div>

    <!-- ════════════════ MON COMPTE ════════════════ -->
    <div v-show="tab === 'account'" class="stack">
      <section class="panel" style="max-width:480px">
        <h2 style="display:flex;align-items:center;gap:0.5rem;margin-top:0">
          <v-icon size="22">mdi-account</v-icon>
          Mon compte
        </h2>
        <p style="color:#555;margin:0 0 1rem">
          Connecté en tant que <strong>{{ auth.username }}</strong>
          <span class="role-chip">{{ auth.isAdmin ? 'Administrateur' : 'Caissier' }}</span>
        </p>

        <label>Ancien mot de passe</label>
        <input v-model="pwd.old" type="password" autocomplete="current-password" />
        <label style="margin-top:0.75rem">Nouveau mot de passe</label>
        <input v-model="pwd.new1" type="password" autocomplete="new-password" />
        <label style="margin-top:0.75rem">Confirmer le nouveau mot de passe</label>
        <input v-model="pwd.new2" type="password" autocomplete="new-password" />

        <div v-if="pwdMessage" :style="pwdOk ? 'color:#1d6f2c' : 'color:#b00020'" style="margin-top:0.75rem;font-weight:600">
          {{ pwdMessage }}
        </div>

        <button class="btn-success" style="margin-top:1rem;display:flex;align-items:center;gap:0.4rem" :disabled="changingPwd" @click="changePassword">
          <v-icon size="16">mdi-lock-reset</v-icon> Changer mon mot de passe
        </button>
      </section>
    </div>

    <!-- ════════════════ CAISSIERS (admin) ════════════════ -->
    <div v-show="tab === 'cashiers'" class="stack">
      <section class="panel">
        <div class="top-actions" style="margin-bottom:1rem">
          <h2 style="display:flex;align-items:center;gap:0.5rem;margin:0">
            <v-icon size="22">mdi-account-multiple</v-icon>
            Caissiers
          </h2>
          <button class="btn-success" style="display:flex;align-items:center;gap:0.4rem" @click="openNewCashier">
            <v-icon size="16">mdi-plus</v-icon> Nouveau caissier
          </button>
        </div>
        <p style="color:#666;margin:0 0 1rem;font-size:0.92rem">
          Les caissiers accèdent à vos événements pour encaisser, mais ne peuvent pas gérer les comptes.
        </p>

        <p v-if="cashiers.length === 0" style="color:#888">Aucun caissier pour le moment.</p>
        <div class="cashier-grid">
          <div v-for="c in cashiers" :key="c.id" class="cashier-card">
            <div style="display:flex;align-items:center;gap:0.6rem;min-width:0">
              <v-icon size="22" style="color:#888">mdi-account-circle</v-icon>
              <div style="min-width:0">
                <div style="font-weight:700;white-space:nowrap;overflow:hidden;text-overflow:ellipsis">{{ c.username }}</div>
                <div style="color:#888;font-size:0.82rem">Caissier</div>
              </div>
            </div>
            <div style="display:flex;gap:0.4rem">
              <button class="btn-warning" style="padding:0.4rem 0.55rem" @click="openEditCashier(c)"><v-icon size="15">mdi-pencil</v-icon></button>
              <button class="btn-danger" style="padding:0.4rem 0.55rem" @click="promptDeleteCashier(c)"><v-icon size="15">mdi-trash-can</v-icon></button>
            </div>
          </div>
        </div>
      </section>
    </div>

    <!-- ════════════════ JOURNAUX (admin) ════════════════ -->
    <div v-show="tab === 'logs'" class="stack">
      <section class="panel">
        <div class="top-actions" style="margin-bottom:1rem">
          <h2 style="display:flex;align-items:center;gap:0.5rem;margin:0">
            <v-icon size="22">mdi-history</v-icon>
            Journal des impressions
          </h2>
          <button class="secondary" style="display:flex;align-items:center;gap:0.35rem" @click="loadLogs">
            <v-icon size="15">mdi-refresh</v-icon> Actualiser
          </button>
        </div>
        <p style="color:#666;margin:0 0 1rem;font-size:0.92rem">
          Qui a imprimé quel ticket, à quelle heure, et le résultat.
        </p>

        <p v-if="logs.length === 0" style="color:#888">Aucune impression enregistrée.</p>
        <div v-else class="table-scroll">
          <table class="table-card">
            <thead>
              <tr><th>Date / heure</th><th>Utilisateur</th><th>Action</th><th>Ticket</th><th>Résultat</th></tr>
            </thead>
            <tbody>
              <tr v-for="l in logs" :key="l.id">
                <td data-label="Date">{{ formatLogDate(l.created_at) }}</td>
                <td data-label="Utilisateur" style="font-weight:600">{{ l.username }}</td>
                <td data-label="Action">{{ logAction(l) }}</td>
                <td data-label="Ticket">{{ l.sale_id ? '#' + l.sale_id : '—' }}</td>
                <td data-label="Résultat">
                  <span class="log-status" :class="`st-${l.status}`">{{ logStatus(l.status) }}</span>
                </td>
              </tr>
            </tbody>
          </table>
        </div>
      </section>
    </div>

    <!-- Dialog caissier (création / édition) -->
    <v-dialog v-model="cashierDialog" max-width="420" persistent>
      <v-card class="pa-1">
        <v-card-title style="display:flex;align-items:center;gap:0.5rem;font-weight:700;padding:1rem 1.25rem 0">
          <v-icon size="20">{{ editingCashier ? 'mdi-pencil' : 'mdi-account-plus' }}</v-icon>
          {{ editingCashier ? 'Modifier le caissier' : 'Nouveau caissier' }}
        </v-card-title>
        <v-card-text class="pa-4">
          <label>Pseudo</label>
          <input v-model.trim="cashierForm.username" autocapitalize="none" autocorrect="off" spellcheck="false" />
          <label style="margin-top:0.75rem">{{ editingCashier ? 'Nouveau mot de passe (laisser vide pour garder)' : 'Mot de passe' }}</label>
          <input v-model="cashierForm.password" type="password" autocomplete="new-password" />
          <div v-if="cashierError" style="color:#b00020;font-weight:600;margin-top:0.6rem">{{ cashierError }}</div>
          <div style="display:flex;gap:0.6rem;margin-top:1rem">
            <button class="btn-success" :disabled="savingCashier" @click="submitCashier">
              <v-icon size="15">mdi-content-save</v-icon> {{ editingCashier ? 'Sauvegarder' : 'Créer' }}
            </button>
            <button class="secondary" @click="cashierDialog = false">Annuler</button>
          </div>
        </v-card-text>
      </v-card>
    </v-dialog>

    <!-- Dialog suppression caissier -->
    <v-dialog v-model="deleteCashierDialog" max-width="400">
      <v-card class="pa-1">
        <v-card-title style="display:flex;align-items:center;gap:0.5rem;color:#b00020;font-weight:700;padding:1rem 1.25rem 0.5rem">
          <v-icon color="error" size="22">mdi-alert-circle</v-icon>
          Supprimer « {{ deletingCashier?.username }} » ?
        </v-card-title>
        <v-card-text style="color:#444;padding:0 1.25rem 0.5rem">Ce caissier ne pourra plus se connecter.</v-card-text>
        <v-card-actions style="padding:0.5rem 1.25rem 1rem;justify-content:flex-end;gap:0.5rem">
          <button class="secondary" @click="deleteCashierDialog = false">Annuler</button>
          <button class="btn-danger" @click="confirmDeleteCashier"><v-icon size="14">mdi-trash-can</v-icon> Supprimer</button>
        </v-card-actions>
      </v-card>
    </v-dialog>

    <!-- Dialog création / édition événement -->
    <v-dialog v-model="eventDialog" max-width="640" persistent>
      <v-card>
        <v-card-title style="display:flex;align-items:center;gap:0.5rem;font-weight:700;padding:1rem 1.25rem 0">
          <v-icon size="20">{{ editingEvent ? 'mdi-pencil' : 'mdi-plus-circle' }}</v-icon>
          {{ editingEvent ? "Modifier l'événement" : 'Nouvel événement' }}
        </v-card-title>
        <v-card-text class="pa-4">
          <div class="event-form-grid">
            <div>
              <label>Nom de l'événement</label>
              <input v-model.trim="eventForm.name" maxlength="120" placeholder="Gala de fin d'année" />

              <label style="margin-top:1rem">Logo / image du haut de ticket</label>
              <div style="display:flex;align-items:center;gap:0.6rem;flex-wrap:wrap">
                <button class="secondary" :disabled="uploading" @click="$refs.logoInput.click()">
                  <v-icon size="16">mdi-upload</v-icon> {{ uploading ? 'Envoi…' : 'Choisir une image' }}
                </button>
                <button v-if="eventForm.logo_url" class="btn-danger" @click="eventForm.logo_url = ''">
                  <v-icon size="14">mdi-close</v-icon> Retirer
                </button>
              </div>
              <input ref="logoInput" type="file" accept="image/*" style="display:none" @change="onLogoChange" />
              <small v-if="logoError" style="color:#b00020">{{ logoError }}</small>

              <label style="margin-top:1rem">Texte sous le logo (haut du ticket)</label>
              <textarea
                v-model="eventForm.ticket_header_text"
                rows="3"
                maxlength="2000"
                placeholder="Twirling Club Belfortain&#10;Gala 2026"
                style="width:100%;border:1px solid #b7b7b7;border-radius:6px;padding:0.6rem 0.75rem;font-size:0.95rem;resize:vertical"
              />
              <small style="color:#888">Une ligne par retour à la ligne. 1re ligne en gras.</small>

              <div v-if="eventError" style="margin-top:0.75rem;color:#b00020;font-weight:600">{{ eventError }}</div>
            </div>

            <!-- Aperçu live de l'en-tête de ticket -->
            <div>
              <label>Aperçu du ticket</label>
              <TicketPreview :html="eventPreviewHtml" />
            </div>
          </div>

          <div style="display:flex;gap:0.75rem;margin-top:1rem">
            <button class="btn-success" :disabled="savingEvent || uploading" @click="submitEvent">
              <v-icon size="16">mdi-content-save</v-icon> {{ editingEvent ? 'Sauvegarder' : 'Créer' }}
            </button>
            <button class="secondary" @click="eventDialog = false">Annuler</button>
          </div>
        </v-card-text>
      </v-card>
    </v-dialog>

    <!-- Dialog suppression événement -->
    <v-dialog v-model="deleteEventDialog" max-width="420">
      <v-card class="pa-1">
        <v-card-title style="display:flex;align-items:center;gap:0.5rem;color:#b00020;font-weight:700;padding:1rem 1.25rem 0.5rem">
          <v-icon color="error" size="22">mdi-alert-circle</v-icon>
          Supprimer « {{ deletingEvent?.name }} » ?
        </v-card-title>
        <v-card-text style="color:#444;padding:0 1.25rem 0.5rem">
          L'événement sera masqué. L'historique des ventes associées est conservé.
        </v-card-text>
        <v-card-actions style="padding:0.5rem 1.25rem 1rem;justify-content:flex-end;gap:0.5rem">
          <button class="secondary" @click="deleteEventDialog = false">Annuler</button>
          <button class="btn-danger" @click="confirmDeleteEvent"><v-icon size="14">mdi-trash-can</v-icon> Supprimer</button>
        </v-card-actions>
      </v-card>
    </v-dialog>
  </div>
</template>

<script setup>
import { computed, onMounted, reactive, ref, watch } from "vue";
import { useRoute } from "vue-router";
import { testEposConnection } from "../utils/ticketPrinter";
import { useEventStore } from "../stores/eventStore";
import { usePrinterStore } from "../stores/printerStore";
import { useAuthStore } from "../stores/authStore";
import { imagesApi } from "../api/images";
import { printerApi } from "../api/printer";
import { systemApi } from "../api/system";
import { authApi } from "../api/auth";
import { voiceApi } from "../api/voice";
import { usersApi, logsApi } from "../api/users";
import { resolveImageUrl } from "../utils/resolveUrl";
import { TICKET_CSS } from "../utils/ticketPrinter";
import TicketPreview from "../components/TicketPreview.vue";

const route = useRoute();
const eventStore = useEventStore();
const printerStore = usePrinterStore();
const auth = useAuthStore();

const tab = ref("config");

/* ─── Mon compte : changement de mot de passe ──────────────────────────── */
const pwd = ref({ old: "", new1: "", new2: "" });
const pwdMessage = ref("");
const pwdOk = ref(false);
const changingPwd = ref(false);

async function changePassword() {
  pwdMessage.value = "";
  if (pwd.value.new1.length < 4) {
    pwdOk.value = false;
    pwdMessage.value = "Le nouveau mot de passe doit faire au moins 4 caractères.";
    return;
  }
  if (pwd.value.new1 !== pwd.value.new2) {
    pwdOk.value = false;
    pwdMessage.value = "Les deux nouveaux mots de passe ne correspondent pas.";
    return;
  }
  changingPwd.value = true;
  try {
    await authApi.changePassword(pwd.value.old, pwd.value.new1);
    pwdOk.value = true;
    pwdMessage.value = "Mot de passe modifié avec succès.";
    pwd.value = { old: "", new1: "", new2: "" };
  } catch (err) {
    pwdOk.value = false;
    pwdMessage.value = err?.response?.data?.detail || "Modification impossible.";
  } finally {
    changingPwd.value = false;
  }
}

/* ─── Caissiers (admin) ────────────────────────────────────────────────── */
const cashiers = ref([]);
const cashierDialog = ref(false);
const deleteCashierDialog = ref(false);
const editingCashier = ref(null);
const deletingCashier = ref(null);
const cashierForm = ref({ username: "", password: "" });
const cashierError = ref("");
const savingCashier = ref(false);

async function loadCashiers() {
  if (!auth.isAdmin) return;
  try {
    const { data } = await usersApi.list();
    cashiers.value = data;
  } catch {
    cashiers.value = [];
  }
}

function openNewCashier() {
  editingCashier.value = null;
  cashierForm.value = { username: "", password: "" };
  cashierError.value = "";
  cashierDialog.value = true;
}

function openEditCashier(c) {
  editingCashier.value = c;
  cashierForm.value = { username: c.username, password: "" };
  cashierError.value = "";
  cashierDialog.value = true;
}

async function submitCashier() {
  cashierError.value = "";
  if (!cashierForm.value.username || cashierForm.value.username.length < 3) {
    cashierError.value = "Le pseudo doit faire au moins 3 caractères.";
    return;
  }
  if (!editingCashier.value && cashierForm.value.password.length < 4) {
    cashierError.value = "Le mot de passe doit faire au moins 4 caractères.";
    return;
  }
  savingCashier.value = true;
  try {
    if (editingCashier.value) {
      const payload = { username: cashierForm.value.username };
      if (cashierForm.value.password) payload.password = cashierForm.value.password;
      await usersApi.update(editingCashier.value.id, payload);
    } else {
      await usersApi.create({ username: cashierForm.value.username, password: cashierForm.value.password });
    }
    await loadCashiers();
    cashierDialog.value = false;
  } catch (err) {
    cashierError.value = err?.response?.data?.detail || "Erreur lors de l'enregistrement.";
  } finally {
    savingCashier.value = false;
  }
}

function promptDeleteCashier(c) {
  deletingCashier.value = c;
  deleteCashierDialog.value = true;
}

async function confirmDeleteCashier() {
  try {
    await usersApi.remove(deletingCashier.value.id);
    await loadCashiers();
  } finally {
    deleteCashierDialog.value = false;
    deletingCashier.value = null;
  }
}

/* ─── Journaux (admin) ─────────────────────────────────────────────────── */
const logs = ref([]);

async function loadLogs() {
  if (!auth.isAdmin) return;
  try {
    const { data } = await logsApi.list();
    logs.value = data;
  } catch {
    logs.value = [];
  }
}

function formatLogDate(value) {
  return new Date(value).toLocaleString("fr-FR", {
    day: "2-digit", month: "2-digit", year: "2-digit",
    hour: "2-digit", minute: "2-digit",
  });
}

function logAction(l) {
  const map = { print: "Impression", reprint: "Réimpression", test: "Test" };
  return map[l.action] || l.action;
}

function logStatus(s) {
  const map = { printed: "Confirmé", queued: "En attente", error: "Erreur" };
  return map[s] || s;
}

/* ─── Accès téléphone (QR code) ────────────────────────────────────────── */
const access = ref(null);

async function loadAccess() {
  try {
    const port = window.location.port || "5173";
    const { data } = await systemApi.access(port);
    access.value = data;
  } catch {
    access.value = null;
  }
}

/* ─── Imprimantes connectées ───────────────────────────────────────────── */
const printers = ref([]);
const loadingPrinters = ref(false);

// Imprimantes regroupées par PC (caisse principale d'abord).
const printerGroups = computed(() => {
  const groups = [];
  for (const p of printers.value) {
    const key = p.pc || "";
    let g = groups.find((x) => x.key === key);
    if (!g) {
      const role = p.role === "principale" ? "caisse principale" : p.role === "secondaire" ? "caisse secondaire" : "";
      g = {
        key,
        label: key ? `Branchées sur ${key}${role ? " (" + role + ")" : ""}` : "Imprimantes",
        printers: [],
        main: p.role === "principale",
      };
      groups.push(g);
    }
    g.printers.push(p);
  }
  return groups.sort((a, b) => Number(b.main) - Number(a.main));
});

async function loadPrinters() {
  loadingPrinters.value = true;
  try {
    const { data } = await printerApi.listPrinters();
    printers.value = data;
    // Présélection : imprimante par défaut si rien n'est encore choisi.
    if (!settings.value.printerName) {
      const def = data.find((p) => p.is_default);
      if (def) settings.value.printerName = def.name;
    }
  } catch {
    printers.value = [];
  } finally {
    loadingPrinters.value = false;
  }
}

/* ─── Configuration imprimante ─────────────────────────────────────────── */
const settings = ref({
  printerName: "",
  connectionMode: "usb",
  printerIp: "",
  printerPort: "8008",
  deviceId: "local_printer",
  autoPrint: false,
});
const saved = ref(false);
const connectionStatus = ref(null);
const testingConnection = ref(false);
const testingPrint = ref(false);

const statusStyle = computed(() => ({
  display: "flex",
  alignItems: "center",
  gap: "0.5rem",
  padding: "0.6rem 1rem",
  borderRadius: "6px",
  background: connectionStatus.value?.ok ? "#f0fdf4" : "#fff0f1",
  border: `1px solid ${connectionStatus.value?.ok ? "#2f9e44" : "#b00020"}`,
  color: connectionStatus.value?.ok ? "#1d6f2c" : "#8e0018",
  fontWeight: 600,
}));

// La configuration est enregistrée SUR LE COMPTE (serveur), pas dans le navigateur :
// elle suit l'utilisateur sur PC, adresse IP et téléphone.
async function saveSettings() {
  try {
    await printerStore.save({
      printer_name: settings.value.printerName || null,
      auto_print: settings.value.autoPrint,
      connection_mode: settings.value.connectionMode,
      printer_ip: settings.value.printerIp || null,
      printer_port: settings.value.printerPort || null,
      device_id: settings.value.deviceId || null,
    });
    saved.value = true;
    setTimeout(() => (saved.value = false), 2500);
  } catch (err) {
    connectionStatus.value = { ok: false, message: "Sauvegarde impossible : " + (err?.message || "") };
  }
}

async function testConnection() {
  testingConnection.value = true;
  connectionStatus.value = null;
  try {
    await testEposConnection(settings.value);
    connectionStatus.value = { ok: true, message: `Connexion réussie à ${settings.value.printerIp}` };
  } catch (err) {
    connectionStatus.value = { ok: false, message: `Connexion impossible : ${err.message}` };
  } finally {
    testingConnection.value = false;
  }
}

// Test d'impression côté serveur, sur l'imprimante choisie.
async function testPrint() {
  if (!settings.value.printerName) {
    connectionStatus.value = { ok: false, message: "Choisissez d'abord une imprimante." };
    return;
  }
  testingPrint.value = true;
  connectionStatus.value = null;
  try {
    const { data } = await printerApi.test(settings.value.printerName);
    connectionStatus.value = { ok: data.confirmed, message: data.message };
  } catch (err) {
    connectionStatus.value = { ok: false, message: err?.response?.data?.detail || "Impression test échouée." };
  } finally {
    testingPrint.value = false;
  }
}

/* ─── Événements ───────────────────────────────────────────────────────── */
const eventDialog = ref(false);
const deleteEventDialog = ref(false);
const editingEvent = ref(null);
const deletingEvent = ref(null);
const eventError = ref("");
const savingEvent = ref(false);
const uploading = ref(false);
const logoError = ref("");
const logoInput = ref(null);

const eventForm = reactive({ name: "", logo_url: "", ticket_header_text: "" });

function resetEventForm(ev) {
  eventForm.name = ev?.name || "";
  eventForm.logo_url = ev?.logo_url || "";
  eventForm.ticket_header_text = ev?.ticket_header_text || "";
}

function openNewEvent() {
  editingEvent.value = null;
  eventError.value = "";
  logoError.value = "";
  resetEventForm(null);
  eventDialog.value = true;
}

function openEditEvent(ev) {
  editingEvent.value = ev;
  eventError.value = "";
  logoError.value = "";
  resetEventForm(ev);
  eventDialog.value = true;
}

async function onLogoChange(event) {
  const file = event.target.files?.[0];
  if (!file) return;
  uploading.value = true;
  logoError.value = "";
  try {
    eventForm.logo_url = await imagesApi.upload(file);
  } catch (err) {
    logoError.value = err?.response?.data?.detail || "Erreur lors de l'envoi de l'image.";
  } finally {
    uploading.value = false;
    if (logoInput.value) logoInput.value.value = "";
  }
}

async function submitEvent() {
  if (!eventForm.name || eventForm.name.length < 2) {
    eventError.value = "Le nom doit faire au moins 2 caractères.";
    return;
  }
  savingEvent.value = true;
  eventError.value = "";
  const payload = {
    name: eventForm.name,
    logo_url: eventForm.logo_url || null,
    ticket_header_text: eventForm.ticket_header_text || null,
  };
  try {
    if (editingEvent.value) await eventStore.update(editingEvent.value.id, payload);
    else await eventStore.create(payload);
    eventDialog.value = false;
  } catch (err) {
    eventError.value = err?.response?.data?.detail || "Erreur lors de l'enregistrement.";
  } finally {
    savingEvent.value = false;
  }
}

function promptDeleteEvent(ev) {
  deletingEvent.value = ev;
  deleteEventDialog.value = true;
}

async function confirmDeleteEvent() {
  if (!deletingEvent.value) return;
  try {
    await eventStore.remove(deletingEvent.value.id);
  } finally {
    deleteEventDialog.value = false;
    deletingEvent.value = null;
  }
}

// Aperçu live de l'en-tête personnalisé.
const eventPreviewHtml = computed(() => {
  const logo = eventForm.logo_url
    ? resolveImageUrl(eventForm.logo_url)
    : new URL("../assets/twirling-logo.png", import.meta.url).href;
  const text = (eventForm.ticket_header_text || "").trim();
  const headerLines = text
    ? text
        .split("\n")
        .map((l) => l.trim())
        .filter(Boolean)
        .map((l, i) => (i === 0 ? `<div class="t-org">${escapeHtml(l)}</div>` : `<div class="t-subtitle">${escapeHtml(l)}</div>`))
        .join("")
    : `<div class="t-org">Twirling Club Belfortain</div><div class="t-subtitle">Point de Vente</div>`;
  return `
    <div class="ticket">
      <div class="t-header">
        <img src="${escapeHtml(logo)}" class="t-logo" alt="" />
        ${headerLines}
      </div>
      <hr class="t-sep" />
      <div class="t-product">Crêpe</div>
      <div class="t-detail">1 x 1,00 € = 1,00 €</div>
      <hr class="t-sep" />
      <div class="t-meta">N° 00001 du ${new Date().toLocaleDateString("fr-FR")}</div>
      <div class="t-footer">1&nbsp;&nbsp;&nbsp;&nbsp;Merci pour votre soutien</div>
    </div>
  `;
});

function escapeHtml(value) {
  return String(value)
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;")
    .replaceAll("'", "&#39;");
}
// (TICKET_CSS importé pour s'assurer que l'aperçu utilise les mêmes styles)
void TICKET_CSS;

/* ─── Init ─────────────────────────────────────────────────────────────── */
function selectTabFromHash() {
  tab.value = route.hash === "#events" ? "events" : "config";
}

watch(() => route.hash, selectTabFromHash);

/* ── Saisie vocale (bêta) ──────────────────────────────────────────────── */
const voiceStatus = ref(null);
const voiceKey = ref("");
const voiceBusy = ref(false);
const voiceMessage = ref("");
const voiceError = ref(false);

async function loadVoiceStatus() {
  try {
    voiceStatus.value = (await voiceApi.status()).data;
  } catch {
    voiceStatus.value = { configured: false };
  }
}

async function saveVoiceKey(key) {
  voiceBusy.value = true;
  voiceMessage.value = "";
  voiceError.value = false;
  try {
    voiceStatus.value = (await voiceApi.saveKey(key)).data;
    voiceKey.value = "";
    if (!key) {
      voiceMessage.value = "Clé retirée.";
      return;
    }
    // Essai réel : une phrase écrite, analysée par Gemini.
    voiceMessage.value = "Clé enregistrée, essai en cours…";
    await voiceApi.products({ text: "un café à un euro, stock dix" });
    voiceMessage.value = "Clé enregistrée et testée : la saisie vocale fonctionne.";
  } catch (e) {
    voiceError.value = true;
    voiceMessage.value = e?.response?.data?.detail || "Impossible d'enregistrer la clé.";
  } finally {
    voiceBusy.value = false;
  }
}

onMounted(() => {
  if (auth.isAdmin) loadVoiceStatus();
});

onMounted(async () => {
  // Charge la configuration imprimante DU COMPTE (serveur).
  try {
    await printerStore.load();
  } catch {
    /* géré par l'intercepteur 401 */
  }
  const cfg = printerStore.config;
  settings.value = {
    printerName: cfg.printer_name || "",
    connectionMode: cfg.connection_mode || "usb",
    printerIp: cfg.printer_ip || "",
    printerPort: cfg.printer_port || "8008",
    deviceId: cfg.device_id || "local_printer",
    autoPrint: Boolean(cfg.auto_print),
  };

  if (!eventStore.loaded) {
    try {
      await eventStore.load();
    } catch {
      /* géré par l'intercepteur 401 */
    }
  }
  await loadPrinters();
  await loadAccess();
  await loadCashiers();
  selectTabFromHash();
});
</script>

<style scoped>
.settings-tabs {
  display: flex;
  gap: 0.5rem;
  margin-bottom: 1.25rem;
  border-bottom: 2px solid var(--border);
  /* Les onglets défilent horizontalement au lieu de déborder la page. */
  overflow-x: auto;
  -webkit-overflow-scrolling: touch;
  scrollbar-width: none;
}

.settings-tabs::-webkit-scrollbar {
  display: none;
}

.tab-btn {
  background: transparent;
  border: none;
  border-bottom: 3px solid transparent;
  border-radius: 0;
  padding: 0.7rem 0.9rem;
  font-weight: 700;
  color: #666;
  display: flex;
  align-items: center;
  gap: 0.4rem;
  margin-bottom: -2px;
  flex-shrink: 0;
  white-space: nowrap;
}

.tab-btn.active {
  color: #000;
  border-bottom-color: #000;
}

/* Boutons mode connexion : encadré vert quand sélectionné */
.mode-btn {
  display: flex;
  align-items: center;
  gap: 0.45rem;
  background: #fff;
  border: 1.5px solid var(--border);
  color: #333;
}

.mode-btn.mode-selected {
  border: 2px solid #2f9e44;
  background: #f0fdf4;
  color: #1d6f2c;
  box-shadow: 0 0 0 1px #2f9e44;
}

.qr-img {
  width: 180px;
  height: 180px;
  border: 1px solid var(--border);
  border-radius: 8px;
  background: #fff;
  padding: 6px;
}

.role-chip {
  display: inline-block;
  margin-left: 0.5rem;
  font-size: 0.78rem;
  font-weight: 700;
  background: #f0f0f0;
  border: 1px solid var(--border);
  border-radius: 999px;
  padding: 0.1rem 0.6rem;
  color: #333;
}

.cashier-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(240px, 1fr));
  gap: 0.75rem;
}

.cashier-card {
  display: flex;
  align-items: center;
  justify-content: space-between;
  gap: 0.5rem;
  border: 1px solid var(--border);
  border-radius: 10px;
  padding: 0.7rem 0.85rem;
  background: #fff;
}

.log-status {
  font-weight: 700;
  font-size: 0.82rem;
  padding: 0.1rem 0.5rem;
  border-radius: 999px;
}
.log-status.st-printed { background: #f0fdf4; color: #1d6f2c; }
.log-status.st-queued { background: #fff8e6; color: #8a6800; }
.log-status.st-error { background: #fff0f1; color: #8e0018; }

.switch-row {
  display: flex;
  align-items: flex-start;
  gap: 0.75rem;
  padding: 0.9rem 1rem;
  background: #f8f8f8;
  border: 1px solid #e0e0e0;
  border-radius: 6px;
  cursor: pointer;
  font-weight: 400;
}

.switch-row input {
  width: 20px;
  height: 20px;
  margin-top: 2px;
  flex-shrink: 0;
}

.events-grid {
  display: grid;
  grid-template-columns: repeat(auto-fill, minmax(260px, 1fr));
  gap: 1rem;
}

.event-card {
  border: 1px solid var(--border);
  border-radius: 10px;
  padding: 0.9rem;
  background: #fff;
}

.event-card.event-current {
  border-color: #2f9e44;
  box-shadow: 0 0 0 1px #2f9e44;
}

.event-card-head {
  display: flex;
  align-items: center;
  gap: 0.7rem;
  margin-bottom: 0.8rem;
}

.event-logo,
.event-logo-ph {
  width: 46px;
  height: 46px;
  border-radius: 8px;
  object-fit: cover;
  flex-shrink: 0;
}

.event-logo-ph {
  background: #f4f4f4;
  border: 1px dashed #ccc;
  display: flex;
  align-items: center;
  justify-content: center;
}

.event-name {
  font-weight: 700;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.event-meta {
  color: #888;
  font-size: 0.82rem;
}

.event-actions {
  display: flex;
  gap: 0.4rem;
  flex-wrap: wrap;
}

.event-actions button {
  padding: 0.4rem 0.6rem;
  font-size: 0.82rem;
}

.event-form-grid {
  display: grid;
  grid-template-columns: 1fr 320px;
  gap: 1.5rem;
}

@media (max-width: 640px) {
  .event-form-grid {
    grid-template-columns: 1fr;
  }
}
</style>
