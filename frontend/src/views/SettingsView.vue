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
              <option value="">Choisir une imprimante</option>
              <optgroup v-for="g in printerGroups" :key="g.key" :label="g.label">
                <option v-for="p in g.printers" :key="p.name" :value="p.name">
                  {{ p.name }}{{ p.offline ? ' (hors ligne)' : '' }}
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
              <button class="secondary" title="Copier des produits d'un autre événement" @click="openCopyProducts(ev)">
                <v-icon size="14">mdi-content-copy</v-icon> Copier des produits
              </button>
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

      <section v-if="auth.isAdmin" class="panel" style="max-width:480px">
        <h2 style="display:flex;align-items:center;gap:0.5rem;margin-top:0">
          <v-icon size="22">mdi-database-export</v-icon>
          Sauvegarde des données
        </h2>
        <p style="color:#555;margin:0 0 1rem;font-size:0.92rem">
          Une copie est faite automatiquement chaque jour sur ce PC (les 30 derniers jours sont gardés).
          Pour être tranquille si le PC tombe en panne, téléchargez aussi une copie et rangez-la sur une clé USB.
        </p>
        <button class="btn-success" style="display:flex;align-items:center;gap:0.4rem" :disabled="backingUp" @click="downloadBackup">
          <v-icon size="16">{{ backingUp ? 'mdi-loading mdi-spin' : 'mdi-download' }}</v-icon>
          Télécharger une sauvegarde
        </button>
        <div v-if="backupMessage" :style="backupOk ? 'color:#1d6f2c' : 'color:#b00020'" style="margin-top:0.75rem;font-weight:600">
          {{ backupMessage }}
        </div>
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
    <v-dialog v-model="eventDialog" max-width="1120" persistent scrollable>
      <v-card class="evd">
        <header class="evd-head">
          <span class="evd-head-icon"><v-icon size="26">{{ editingEvent ? 'mdi-pencil' : 'mdi-calendar-plus' }}</v-icon></span>
          <div>
            <h2>{{ editingEvent ? "Modifier l'événement" : 'Nouvel événement' }}</h2>
            <p>Le nom, le ticket imprimé et les fonctions de la caisse pour cet événement. L'aperçu à droite se met à jour pendant que vous tapez.</p>
          </div>
          <button class="evd-close" title="Fermer sans enregistrer" @click="eventDialog = false"><v-icon size="22">mdi-close</v-icon></button>
        </header>

        <v-card-text class="evd-body">
          <div class="evd-grid">
            <div class="evd-form">
              <!-- 1. Informations -->
              <section class="evd-sec">
                <h3><span class="evd-num">1</span> Informations</h3>
                <label for="ev-name">Nom de l'événement</label>
                <input id="ev-name" v-model.trim="eventForm.name" maxlength="120" placeholder="Gala de Noël 2026" class="evd-input" />
                <small>Visible dans la caisse, l'historique et les exports.</small>
              </section>

              <!-- 2. Haut du ticket -->
              <section class="evd-sec">
                <h3><span class="evd-num">2</span> Haut du ticket</h3>
                <div class="evd-logo-row">
                  <div class="evd-logo-box">
                    <img v-if="eventForm.logo_url" :src="resolveImageUrl(eventForm.logo_url)" alt="" />
                    <img v-else :src="defaultLogo" alt="" class="evd-logo-default" />
                  </div>
                  <div class="evd-logo-actions">
                    <strong>Logo</strong>
                    <small>{{ eventForm.logo_url ? 'Image de l\'événement.' : 'Logo du club utilisé par défaut.' }} Imprimé en noir et blanc.</small>
                    <div class="evd-btns">
                      <button class="secondary" :disabled="uploading" @click="$refs.logoInput.click()">
                        <v-icon size="16">mdi-upload</v-icon> {{ uploading ? 'Envoi…' : 'Choisir une image' }}
                      </button>
                      <button v-if="eventForm.logo_url" class="btn-danger" @click="eventForm.logo_url = ''">
                        <v-icon size="14">mdi-close</v-icon> Retirer
                      </button>
                    </div>
                  </div>
                </div>
                <input ref="logoInput" type="file" accept="image/*" style="display:none" @change="onLogoChange" />
                <small v-if="logoError" class="evd-error">{{ logoError }}</small>

                <label for="ev-header">Texte sous le logo</label>
                <textarea id="ev-header" v-model="eventForm.ticket_header_text" rows="3" maxlength="2000" class="evd-input" placeholder="Twirling Club Belfortain&#10;Gala de Noël 2026" />
                <small>Une ligne par retour à la ligne. La 1re ligne est en gras. Vide : « Twirling Club Belfortain / Point de Vente ».</small>
              </section>

              <!-- 3. Bas du ticket -->
              <section class="evd-sec">
                <h3><span class="evd-num">3</span> Bas du ticket</h3>
                <label for="ev-footer">Message de fin</label>
                <textarea id="ev-footer" v-model="eventForm.ticket_footer_text" rows="2" maxlength="2000" class="evd-input" placeholder="Merci pour votre soutien&#10;Retrouvez-nous sur Facebook : Twirling Club Belfortain" />
                <small>Vide : « Merci pour votre soutien ». Les lignes suivantes s'impriment en dessous.</small>

                <label>Images des partenaires <span class="evd-count">{{ eventForm.partner_logos.length }} / {{ MAX_PARTNERS }}</span></label>
                <div class="evd-partners">
                  <div v-for="(p, i) in eventForm.partner_logos" :key="p + i" class="evd-partner">
                    <img :src="resolveImageUrl(p)" alt="" />
                    <button class="evd-partner-del" title="Retirer cette image" @click="eventForm.partner_logos.splice(i, 1)"><v-icon size="14">mdi-close</v-icon></button>
                  </div>
                  <button
                    v-if="eventForm.partner_logos.length < MAX_PARTNERS"
                    class="evd-partner evd-partner--add"
                    :disabled="uploadingPartner"
                    @click="$refs.partnerInput.click()"
                  >
                    <v-icon size="22">{{ uploadingPartner ? 'mdi-loading mdi-spin' : 'mdi-plus' }}</v-icon>
                    <span>{{ uploadingPartner ? 'Envoi…' : 'Ajouter' }}</span>
                  </button>
                </div>
                <input ref="partnerInput" type="file" accept="image/*" multiple style="display:none" @change="onPartnerChange" />
                <small v-if="partnerError" class="evd-error">{{ partnerError }}</small>
                <small v-else>Sponsors, mairie, commerces… Imprimés 3 par ligne, en noir et blanc. Préférez des logos sur fond blanc.</small>
              </section>

              <!-- 4. Fonctions -->
              <section class="evd-sec">
                <h3><span class="evd-num">4</span> Fonctions de la caisse</h3>
                <p class="evd-intro">Désactivez ce qui ne sert pas pour cet événement : la caisse reste plus simple.</p>
                <div class="evd-switches">
                  <label v-for="o in CAISSE_OPTIONS" :key="o.key" class="evd-switch" :class="{ off: !eventForm.options[o.key] }">
                    <v-icon size="22" class="evd-switch-icon">{{ o.icon }}</v-icon>
                    <span class="evd-switch-text">
                      <strong>{{ o.label }}</strong>
                      <small>{{ o.help }}</small>
                      <span v-if="o.key === 'low_stock' && eventForm.options.low_stock" class="evd-threshold" @click.prevent>
                        À partir de
                        <input v-model.number="eventForm.low_stock_threshold" type="number" min="1" max="100000" @click.stop />
                        articles restants
                      </span>
                    </span>
                    <input v-model="eventForm.options[o.key]" type="checkbox" class="evd-toggle" />
                  </label>
                </div>
              </section>

              <!-- 5. Ticket imprimé -->
              <section class="evd-sec">
                <h3><span class="evd-num">5</span> Ce qui s'imprime sur le ticket</h3>
                <div class="evd-switches">
                  <label v-for="o in TICKET_OPTIONS" :key="o.key" class="evd-switch" :class="{ off: !eventForm.options[o.key] }">
                    <v-icon size="22" class="evd-switch-icon">{{ o.icon }}</v-icon>
                    <span class="evd-switch-text">
                      <strong>{{ o.label }}</strong>
                      <small>{{ o.help }}</small>
                    </span>
                    <input v-model="eventForm.options[o.key]" type="checkbox" class="evd-toggle" />
                  </label>
                </div>
              </section>
            </div>

            <!-- Aperçu -->
            <aside class="evd-preview">
              <div class="evd-preview-inner">
                <h3><v-icon size="20">mdi-printer-eye</v-icon> Aperçu du ticket</h3>
                <p>Exemple avec 2 produits, tel qu'il sortira de l'imprimante.</p>
                <TicketPreview :html="eventPreviewHtml" />
              </div>
            </aside>
          </div>
        </v-card-text>

        <footer class="evd-foot">
          <span v-if="eventError" class="evd-error evd-foot-error"><v-icon size="18">mdi-alert-circle</v-icon> {{ eventError }}</span>
          <button class="secondary" @click="eventDialog = false">Annuler</button>
          <button class="btn-success evd-save" :disabled="savingEvent || uploading || uploadingPartner" @click="submitEvent">
            <v-icon size="18">mdi-content-save</v-icon> {{ savingEvent ? 'Enregistrement…' : editingEvent ? 'Enregistrer' : "Créer l'événement" }}
          </button>
        </footer>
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
    <!-- Copier des produits d'un autre événement -->
    <v-dialog v-model="copyDialog" max-width="720" scrollable :persistent="copying">
      <v-card class="cpd">
        <div class="cpd-head">
          <div class="cpd-head-icon"><v-icon size="22">mdi-content-copy</v-icon></div>
          <div style="min-width:0">
            <div class="cpd-title">Copier des produits</div>
            <div class="cpd-sub">vers « {{ copyTarget?.name }} »</div>
          </div>
          <button class="cpd-close" title="Fermer" :disabled="copying" @click="copyDialog = false">
            <v-icon size="20">mdi-close</v-icon>
          </button>
        </div>

        <v-card-text class="cpd-body">
          <!-- Résultat -->
          <div v-if="copyResult" class="cpd-done">
            <v-icon size="44" color="success">mdi-check-circle</v-icon>
            <div class="cpd-done-title">{{ copyResult.copied }} produit(s) copié(s)</div>
            <div v-if="copyResult.removed" class="cpd-done-line">
              {{ copyResult.removed }} ancien(s) produit(s) retiré(s) de la caisse (leurs ventes restent dans l'historique).
            </div>
            <div v-if="copyResult.skipped.length" class="cpd-done-line cpd-warn">
              Déjà présent(s), non copié(s) : {{ copyResult.skipped.join(", ") }}
            </div>
          </div>

          <template v-else>
            <!-- 1. Événement source -->
            <div class="cpd-step"><span class="cpd-num">1</span> Copier depuis</div>
            <p v-if="copySources.length === 0" class="cpd-empty">
              Aucun autre événement n'a de produits à copier.
            </p>
            <div v-else class="cpd-flow">
            <div class="cpd-sources">
              <button
                v-for="ev in copySources"
                :key="ev.id"
                type="button"
                class="cpd-source"
                :class="{ active: copySourceId === ev.id }"
                @click="selectCopySource(ev.id)"
              >
                <img v-if="ev.logo_url" :src="resolveImageUrl(ev.logo_url)" alt="" />
                <span v-else class="cpd-source-ph"><v-icon size="16">mdi-calendar</v-icon></span>
                <span class="cpd-source-text">
                  <strong>{{ ev.name }}</strong>
                  <small>{{ ev.products_count }} produit(s)</small>
                </span>
              </button>
            </div>
            <!-- Flèche vers l'événement qui reçoit les produits -->
            <div class="cpd-arrow" aria-hidden="true"><v-icon size="26">mdi-arrow-right-bold</v-icon></div>
            <div class="cpd-target" :title="copyTarget?.name">
              <img v-if="copyTarget?.logo_url" :src="resolveImageUrl(copyTarget.logo_url)" alt="" />
              <span v-else class="cpd-source-ph"><v-icon size="16">mdi-calendar-star</v-icon></span>
              <span class="cpd-source-text">
                <small class="cpd-target-label">Copié vers</small>
                <strong>{{ copyTarget?.name }}</strong>
                <small>{{ copyTarget?.products_count || 0 }} produit(s) actuellement</small>
              </span>
            </div>
            </div>

            <!-- 2. Produits -->
            <template v-if="copySourceId">
              <div class="cpd-step">
                <span class="cpd-num">2</span> Produits à copier
                <button type="button" class="cpd-link" @click="toggleAllCopy">
                  {{ copySelected.length === copyProducts.length ? "Tout décocher" : "Tout cocher" }}
                </button>
              </div>
              <p v-if="copyLoading" class="cpd-empty">Chargement…</p>
              <div v-else class="cpd-products">
                <label v-for="p in copyProducts" :key="p.id" class="cpd-product" :class="{ off: !copySelected.includes(p.id) }">
                  <input v-model="copySelected" type="checkbox" :value="p.id" />
                  <img v-if="p.image_url" :src="resolveImageUrl(p.image_url)" alt="" />
                  <span v-else class="cpd-product-ph"><v-icon size="16">mdi-image-off</v-icon></span>
                  <span class="cpd-product-name">{{ p.name }}</span>
                  <span v-if="copyNames.has(p.name.toLowerCase()) && copyMode === 'add'" class="cpd-tag">déjà présent</span>
                  <span class="cpd-product-price">{{ Number(p.price).toFixed(2).replace(".", ",") }} €</span>
                </label>
              </div>

              <!-- 3. Mode (seulement s'il y a déjà des produits) -->
              <template v-if="copyTarget?.products_count > 0">
              <div class="cpd-step"><span class="cpd-num">3</span> Et les produits déjà dans « {{ copyTarget?.name }} » ?</div>
              <div class="cpd-modes">
                <button type="button" class="cpd-mode" :class="{ active: copyMode === 'add' }" @click="copyMode = 'add'">
                  <v-icon size="22">mdi-plus-box-multiple</v-icon>
                  <span>
                    <strong>Ajouter</strong>
                    <small>Les {{ copyTarget?.products_count || 0 }} produit(s) actuels sont gardés. Un produit portant déjà le même nom n'est pas copié.</small>
                  </span>
                </button>
                <button type="button" class="cpd-mode danger" :class="{ active: copyMode === 'replace' }" @click="copyMode = 'replace'">
                  <v-icon size="22">mdi-swap-horizontal-bold</v-icon>
                  <span>
                    <strong>Écraser</strong>
                    <small>Les {{ copyTarget?.products_count || 0 }} produit(s) actuels sont retirés de la caisse et remplacés. Leurs ventes restent dans l'historique.</small>
                  </span>
                </button>
              </div>
              </template>
              <p v-if="copyIgnored" class="cpd-hint">
                {{ copyIgnored }} produit(s) coché(s) existe(nt) déjà dans « {{ copyTarget?.name }} » : ils ne seront pas copiés
                {{ copyCount === 0 ? "— choisissez « Écraser » pour les remplacer." : "." }}
              </p>
              <label class="cpd-stock">
                <input v-model="copyStock" type="checkbox" />
                Reprendre les quantités en stock (sinon le stock part de 0)
              </label>
            </template>
            <p v-if="copyError" class="cpd-error">{{ copyError }}</p>
          </template>
        </v-card-text>

        <div class="cpd-foot">
          <template v-if="copyResult">
            <button class="btn-success" @click="copyDialog = false">Terminé</button>
          </template>
          <template v-else>
            <button class="secondary" :disabled="copying" @click="copyDialog = false">Annuler</button>
            <button
              :class="copyMode === 'replace' ? 'btn-danger' : 'btn-success'"
              :disabled="!copySourceId || copyCount === 0 || copying"
              @click="submitCopy"
            >
              <v-icon size="16">{{ copyMode === 'replace' ? 'mdi-swap-horizontal-bold' : 'mdi-content-copy' }}</v-icon>
              {{ copying ? "Copie…" : (copyMode === 'replace' ? "Écraser avec " : "Copier ") + copyCount + " produit(s)" }}
            </button>
          </template>
        </div>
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
import { eventsApi } from "../api/events";
import { productsApi } from "../api/products";
import { printerApi } from "../api/printer";
import { systemApi } from "../api/system";
import { authApi } from "../api/auth";
import { voiceApi } from "../api/voice";
import { usersApi } from "../api/users";
import { backupApi } from "../api/backup";
import { downloadBlob } from "../utils/exporter";
import { resolveImageUrl } from "../utils/resolveUrl";
import { buildSampleTicket } from "../utils/ticketPrinter";
import { ALL_OPTIONS, CAISSE_OPTIONS, TICKET_OPTIONS, ticketLayout } from "../utils/eventOptions";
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
  if (pwd.value.new1.length < 8) {
    pwdOk.value = false;
    pwdMessage.value = "Le nouveau mot de passe doit faire au moins 8 caractères.";
    return;
  }
  if (pwd.value.new1 !== pwd.value.new2) {
    pwdOk.value = false;
    pwdMessage.value = "Les deux nouveaux mots de passe ne correspondent pas.";
    return;
  }
  changingPwd.value = true;
  try {
    const { data } = await authApi.changePassword(pwd.value.old, pwd.value.new1);
    // Nouvelle session (les autres appareils sont déconnectés).
    if (data?.access_token) auth._setSession(data);
    pwdOk.value = true;
    pwdMessage.value = data?.detail || "Mot de passe modifié avec succès.";
    pwd.value = { old: "", new1: "", new2: "" };
  } catch (err) {
    pwdOk.value = false;
    pwdMessage.value = err?.response?.data?.detail || "Modification impossible.";
  } finally {
    changingPwd.value = false;
  }
}

/* ─── Sauvegarde (admin) ──────────────────────────────────────────────── */
const backingUp = ref(false);
const backupMessage = ref("");
const backupOk = ref(false);

async function downloadBackup() {
  backingUp.value = true;
  backupMessage.value = "";
  try {
    const { blob, filename } = await backupApi.download();
    downloadBlob(blob, filename);
    backupOk.value = true;
    backupMessage.value = "Sauvegarde téléchargée (dossier Téléchargements).";
  } catch (err) {
    backupOk.value = false;
    backupMessage.value = err?.response?.data?.detail || "Sauvegarde impossible.";
  } finally {
    backingUp.value = false;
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
  if ((!editingCashier.value || cashierForm.value.password) && cashierForm.value.password.length < 8) {
    cashierError.value = "Le mot de passe doit faire au moins 8 caractères.";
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
const uploadingPartner = ref(false);
const partnerError = ref("");
const partnerInput = ref(null);
const MAX_PARTNERS = 6;
const defaultLogo = new URL("../assets/twirling-logo.png", import.meta.url).href;

const allOptionsOn = () => Object.fromEntries(ALL_OPTIONS.map((o) => [o.key, true]));
const eventForm = reactive({
  name: "",
  logo_url: "",
  ticket_header_text: "",
  ticket_footer_text: "",
  partner_logos: [],
  low_stock_threshold: 5,
  options: allOptionsOn(),
});

function resetEventForm(ev) {
  eventForm.name = ev?.name || "";
  eventForm.logo_url = ev?.logo_url || "";
  eventForm.ticket_header_text = ev?.ticket_header_text || "";
  eventForm.ticket_footer_text = ev?.ticket_footer_text || "";
  eventForm.partner_logos = [...(ev?.partner_logos || [])];
  const threshold = ev?.low_stock_threshold ?? 5;
  eventForm.low_stock_threshold = threshold > 0 ? threshold : 5;
  eventForm.options = { ...allOptionsOn(), ...(ev?.options || {}) };
  // Ancien réglage « seuil 0 » = pas d'alerte.
  if (ev && threshold === 0) eventForm.options.low_stock = false;
}

function openNewEvent() {
  editingEvent.value = null;
  eventError.value = "";
  logoError.value = "";
  partnerError.value = "";
  resetEventForm(null);
  eventDialog.value = true;
}

function openEditEvent(ev) {
  editingEvent.value = ev;
  eventError.value = "";
  logoError.value = "";
  partnerError.value = "";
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

// Plusieurs images d'un coup, dans la limite de 6.
async function onPartnerChange(event) {
  const files = [...(event.target.files || [])].slice(0, MAX_PARTNERS - eventForm.partner_logos.length);
  if (!files.length) return;
  uploadingPartner.value = true;
  partnerError.value = "";
  try {
    for (const file of files) eventForm.partner_logos.push(await imagesApi.upload(file));
  } catch (err) {
    partnerError.value = err?.response?.data?.detail || "Erreur lors de l'envoi de l'image.";
  } finally {
    uploadingPartner.value = false;
    if (partnerInput.value) partnerInput.value.value = "";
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
    ticket_footer_text: eventForm.ticket_footer_text.trim() || null,
    partner_logos: eventForm.partner_logos,
    low_stock_threshold: Math.max(1, Math.round(Number(eventForm.low_stock_threshold) || 5)),
    options: { ...eventForm.options },
  };
  try {
    if (editingEvent.value) {
      await eventStore.update(editingEvent.value.id, payload);
    } else {
      await eventStore.create(payload);
    }
    eventDialog.value = false;
  } catch (err) {
    const d = err?.response?.data?.detail;
    eventError.value = (Array.isArray(d) ? d[0]?.msg : d) || "Erreur lors de l'enregistrement.";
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

// --- Copier des produits d'un autre événement ---
const copyDialog = ref(false);
const copyTarget = ref(null);
const copySourceId = ref(null);
const copyProducts = ref([]);
const copySelected = ref([]);
const copyTargetNames = ref([]);
const copyMode = ref("add");
const copyStock = ref(true);
const copyLoading = ref(false);
const copying = ref(false);
const copyError = ref("");
const copyResult = ref(null);

const copySources = computed(() =>
  eventStore.events.filter((e) => e.id !== copyTarget.value?.id && e.products_count > 0)
);
const copyNames = computed(() => new Set(copyTargetNames.value.map((n) => n.toLowerCase())));
// Produits cochés qui seront vraiment copiés (en mode « Ajouter », un nom déjà présent est ignoré).
const copyIgnored = computed(() =>
  copyMode.value === "add"
    ? copyProducts.value.filter((p) => copySelected.value.includes(p.id) && copyNames.value.has(p.name.toLowerCase())).length
    : 0
);
const copyCount = computed(() => copySelected.value.length - copyIgnored.value);

async function openCopyProducts(ev) {
  copyTarget.value = ev;
  copySourceId.value = null;
  copyProducts.value = [];
  copySelected.value = [];
  copyMode.value = "add";
  copyStock.value = true;
  copyError.value = "";
  copyResult.value = null;
  copyDialog.value = true;
  try {
    const { data } = await productsApi.list(ev.id);
    copyTargetNames.value = data.map((p) => p.name);
  } catch {
    copyTargetNames.value = [];
  }
  if (copySources.value.length === 1) selectCopySource(copySources.value[0].id);
}

async function selectCopySource(id) {
  copySourceId.value = id;
  copyError.value = "";
  copyLoading.value = true;
  try {
    const { data } = await productsApi.list(id);
    copyProducts.value = [...data].sort((a, b) => a.name.localeCompare(b.name, "fr"));
    copySelected.value = copyProducts.value.map((p) => p.id);
  } catch (e) {
    copyProducts.value = [];
    copySelected.value = [];
    copyError.value = e?.response?.data?.detail || "Impossible de charger les produits.";
  } finally {
    copyLoading.value = false;
  }
}

function toggleAllCopy() {
  copySelected.value =
    copySelected.value.length === copyProducts.value.length ? [] : copyProducts.value.map((p) => p.id);
}

async function submitCopy() {
  copying.value = true;
  copyError.value = "";
  try {
    const { data } = await eventsApi.copyProducts(copyTarget.value.id, {
      source_event_id: copySourceId.value,
      mode: copyMode.value,
      product_ids: copySelected.value,
      copy_stock: copyStock.value,
    });
    copyResult.value = data;
    await eventStore.load();
  } catch (e) {
    const detail = e?.response?.data?.detail;
    copyError.value = typeof detail === "string" ? detail : "La copie a échoué.";
  } finally {
    copying.value = false;
  }
}

// Aperçu live du ticket avec les réglages en cours.
const eventPreviewHtml = computed(() =>
  buildSampleTicket(
    ticketLayout({
      ...eventForm,
      ticket_footer_text: eventForm.ticket_footer_text,
      partner_logos: eventForm.partner_logos,
    })
  )
);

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

/* Téléphone : les 4 onglets visibles d'un coup, en grille 2 × 2. */
@media (max-width: 640px) {
  .settings-tabs {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: 0.4rem;
    border-bottom: none;
    overflow: visible;
  }
  .tab-btn {
    justify-content: center;
    border: 1.5px solid var(--border);
    border-radius: 8px;
    margin-bottom: 0;
    padding: 0.55rem 0.4rem;
    font-size: 0.9rem;
    background: #fff;
  }
  .tab-btn.active {
    border-color: #000;
    background: #f1f3f5;
  }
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

/* ─── Fenêtre « Modifier l'événement » ─────────────────────────────────── */
.evd { border-radius: 14px !important; overflow: hidden; }
.evd-head {
  display: flex;
  align-items: flex-start;
  gap: 1rem;
  padding: 1.4rem 1.6rem 1.2rem;
  border-bottom: 1px solid var(--border);
}
.evd-head-icon {
  flex-shrink: 0;
  width: 48px;
  height: 48px;
  border-radius: 12px;
  display: flex;
  align-items: center;
  justify-content: center;
  background: #ebfbee;
  color: #2f9e44;
}
.evd-head h2 { margin: 0 0 0.2rem; font-size: 1.45rem; }
.evd-head p { margin: 0; color: #666; font-size: 0.97rem; max-width: 640px; }
.evd-close {
  margin-left: auto;
  background: transparent;
  border: none;
  color: #666;
  padding: 0.35rem;
  border-radius: 8px;
  min-height: 0;
}
.evd-close:hover { background: #f1f3f5; color: #111; }

.evd-body { padding: 0 !important; background: #f8f9fa; }
.evd-grid { display: grid; grid-template-columns: minmax(0, 1fr) 360px; }
.evd-form { padding: 1.4rem 1.6rem; display: flex; flex-direction: column; gap: 1.1rem; }
.evd-sec {
  background: #fff;
  border: 1px solid var(--border);
  border-radius: 12px;
  padding: 1.2rem 1.3rem 1.3rem;
  display: flex;
  flex-direction: column;
}
.evd-sec h3 { display: flex; align-items: center; gap: 0.6rem; margin: 0 0 0.9rem; font-size: 1.12rem; }
.evd-num {
  width: 28px;
  height: 28px;
  border-radius: 50%;
  background: #2f9e44;
  color: #fff;
  font-size: 0.9rem;
  font-weight: 800;
  display: inline-flex;
  align-items: center;
  justify-content: center;
}
.evd-sec label { font-weight: 700; font-size: 0.97rem; margin: 0.9rem 0 0.35rem; display: flex; align-items: center; gap: 0.5rem; }
.evd-sec > label:first-of-type { margin-top: 0; }
.evd-sec small { color: #777; font-size: 0.86rem; margin-top: 0.35rem; line-height: 1.4; }
.evd-input {
  width: 100%;
  border: 1px solid #b7b7b7;
  border-radius: 8px;
  padding: 0.7rem 0.85rem;
  font-size: 1.02rem;
  font-family: inherit;
  resize: vertical;
  background: #fff;
}
.evd-input:focus { outline: none; border-color: #2f9e44; box-shadow: 0 0 0 3px rgba(47, 158, 68, 0.15); }
.evd-error { color: #b00020 !important; font-weight: 600; }
.evd-intro { margin: -0.4rem 0 0.8rem; color: #666; font-size: 0.93rem; }
.evd-count { margin-left: auto; font-weight: 600; font-size: 0.82rem; color: #888; }

.evd-logo-row { display: flex; gap: 1rem; align-items: center; margin-bottom: 0.4rem; }
.evd-logo-box {
  width: 96px;
  height: 96px;
  flex-shrink: 0;
  border: 1px dashed #ced4da;
  border-radius: 12px;
  background: #fff;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 8px;
}
.evd-logo-box img { max-width: 100%; max-height: 100%; object-fit: contain; }
.evd-logo-default { opacity: 0.55; }
.evd-logo-actions { display: flex; flex-direction: column; min-width: 0; }
.evd-logo-actions small { margin: 0.1rem 0 0.6rem; }
.evd-btns { display: flex; gap: 0.5rem; flex-wrap: wrap; }

.evd-partners { display: grid; grid-template-columns: repeat(auto-fill, minmax(104px, 1fr)); gap: 0.7rem; }
.evd-partner {
  position: relative;
  height: 84px;
  border: 1px solid var(--border);
  border-radius: 10px;
  background: #fff;
  display: flex;
  align-items: center;
  justify-content: center;
  padding: 8px;
}
.evd-partner img { max-width: 100%; max-height: 100%; object-fit: contain; }
.evd-partner-del {
  position: absolute;
  top: -8px;
  right: -8px;
  width: 24px;
  height: 24px;
  min-height: 0;
  padding: 0;
  border-radius: 50%;
  border: none;
  background: #e03131;
  color: #fff;
  display: flex;
  align-items: center;
  justify-content: center;
  box-shadow: 0 1px 4px rgba(0, 0, 0, 0.2);
}
.evd-partner--add {
  flex-direction: column;
  gap: 0.2rem;
  border: 2px dashed #b2f2bb;
  background: #f4fcf5;
  color: #2b8a3e;
  font-weight: 700;
  font-size: 0.88rem;
  cursor: pointer;
}
.evd-partner--add:hover:not(:disabled) { border-color: #2f9e44; background: #ebfbee; }

.evd-switches { display: flex; flex-direction: column; gap: 0.55rem; }
.evd-switch {
  display: flex !important;
  align-items: center;
  gap: 0.9rem;
  margin: 0 !important;
  padding: 0.8rem 0.95rem;
  border: 1px solid var(--border);
  border-radius: 10px;
  cursor: pointer;
  font-weight: 400 !important;
  transition: background 0.15s, border-color 0.15s;
}
.evd-switch:hover { background: #f8f9fa; }
.evd-switch-icon { color: #2f9e44; flex-shrink: 0; }
.evd-switch.off .evd-switch-icon { color: #adb5bd; }
.evd-switch.off strong { color: #868e96; }
.evd-switch-text { display: flex; flex-direction: column; min-width: 0; flex: 1; }
.evd-switch-text strong { font-size: 1rem; }
.evd-switch-text small { margin-top: 0.1rem; }
.evd-threshold {
  display: inline-flex;
  align-items: center;
  gap: 0.45rem;
  margin-top: 0.5rem;
  font-size: 0.9rem;
  color: #444;
  cursor: default;
}
.evd-threshold input { width: 84px; padding: 0.3rem 0.5rem; border: 1px solid #b7b7b7; border-radius: 6px; font-size: 0.95rem; }

/* Interrupteur vert */
.evd-toggle {
  appearance: none;
  flex-shrink: 0;
  width: 46px !important;
  height: 26px !important;
  min-height: 0 !important;
  padding: 0 !important;
  border-radius: 999px;
  background: #ced4da;
  position: relative;
  cursor: pointer;
  transition: background 0.2s;
  margin: 0;
  border: none;
}
.evd-toggle::after {
  content: "";
  position: absolute;
  top: 3px;
  left: 3px;
  width: 20px;
  height: 20px;
  border-radius: 50%;
  background: #fff;
  box-shadow: 0 1px 3px rgba(0, 0, 0, 0.25);
  transition: transform 0.2s;
}
.evd-toggle:checked { background: #2f9e44; }
.evd-toggle:checked::after { transform: translateX(20px); }
.evd-toggle:focus-visible { outline: 3px solid rgba(47, 158, 68, 0.35); outline-offset: 2px; }

.evd-preview { border-left: 1px solid var(--border); background: #eef0f2; }
.evd-preview-inner { position: sticky; top: 0; padding: 1.4rem 1.3rem; display: flex; flex-direction: column; align-items: center; }
.evd-preview h3 { display: flex; align-items: center; gap: 0.45rem; margin: 0 0 0.25rem; font-size: 1.05rem; align-self: flex-start; }
.evd-preview p { margin: 0 0 1rem; color: #666; font-size: 0.88rem; align-self: flex-start; }

.evd-foot {
  display: flex;
  align-items: center;
  justify-content: flex-end;
  gap: 0.75rem;
  padding: 1rem 1.6rem;
  border-top: 1px solid var(--border);
  background: #fff;
}
.evd-foot-error { margin-right: auto; display: inline-flex; align-items: center; gap: 0.35rem; }
.evd-save { font-size: 1.02rem; padding: 0.7rem 1.4rem; display: inline-flex; align-items: center; gap: 0.4rem; }

@media (max-width: 900px) {
  .evd-grid { grid-template-columns: 1fr; }
  .evd-preview { border-left: none; border-top: 1px solid var(--border); }
  .evd-form { padding: 1rem; }
}
/* --- Copier des produits --- */
.cpd { border-radius: 14px !important; overflow: hidden; }
.cpd-head {
  display: flex;
  align-items: center;
  gap: 0.8rem;
  padding: 1.1rem 1.4rem;
  border-bottom: 1px solid var(--border);
  background: #fff;
}
.cpd-head-icon {
  width: 40px; height: 40px;
  border-radius: 10px;
  background: #ebfbee;
  color: #2f9e44;
  display: flex; align-items: center; justify-content: center;
  flex-shrink: 0;
}
.cpd-title { font-size: 1.15rem; font-weight: 800; }
.cpd-sub { color: #666; font-size: 0.9rem; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.cpd-close {
  margin-left: auto;
  background: transparent !important;
  border: none !important;
  color: #666 !important;
  padding: 0.35rem !important;
  border-radius: 8px;
}
.cpd-close:hover { background: #f1f3f5 !important; }
.cpd-body { padding: 1.1rem 1.4rem !important; background: #f8f9fa; }
.cpd-step {
  display: flex;
  align-items: center;
  gap: 0.55rem;
  font-weight: 700;
  margin: 0.4rem 0 0.6rem;
}
.cpd-step:not(:first-child) { margin-top: 1.2rem; }
.cpd-num {
  width: 22px; height: 22px;
  border-radius: 50%;
  background: #2f9e44;
  color: #fff;
  font-size: 0.75rem;
  display: flex; align-items: center; justify-content: center;
}
.cpd-link {
  margin-left: auto;
  background: transparent !important;
  border: none !important;
  color: #1c7ed6 !important;
  font-weight: 600;
  padding: 0 !important;
  font-size: 0.85rem;
}
.cpd-empty { color: #888; margin: 0.3rem 0; }
.cpd-num { user-select: none; }
.cpd-flow { display: grid; grid-template-columns: minmax(0, 1fr) auto minmax(0, 240px); gap: 0.7rem; align-items: center; }
.cpd-arrow {
  width: 40px; height: 40px;
  border-radius: 50%;
  background: #2f9e44;
  color: #fff;
  display: flex; align-items: center; justify-content: center;
  box-shadow: 0 2px 6px rgba(47, 158, 68, 0.35);
}
.cpd-target {
  display: flex;
  align-items: center;
  gap: 0.6rem;
  min-width: 0;
  border: 1.5px dashed #2f9e44;
  border-radius: 10px;
  padding: 0.55rem 0.7rem;
  background: #fff;
}
.cpd-target img {
  width: 34px; height: 34px;
  border-radius: 8px;
  object-fit: contain;
  background: #f1f3f5;
  flex-shrink: 0;
}
.cpd-target .cpd-source-ph { color: #2f9e44; background: #ebfbee; }
.cpd-target-label { color: #2f9e44 !important; font-weight: 700; text-transform: uppercase; font-size: 0.68rem; letter-spacing: 0.04em; }
.cpd-sources { display: grid; grid-template-columns: repeat(auto-fill, minmax(190px, 1fr)); gap: 0.5rem; }
.cpd-source {
  display: flex !important;
  align-items: center;
  gap: 0.6rem;
  text-align: left;
  background: #fff !important;
  color: inherit !important;
  border: 1.5px solid var(--border) !important;
  border-radius: 10px;
  padding: 0.55rem 0.7rem !important;
  font-weight: 400 !important;
}
.cpd-source:hover { border-color: #8ce99a !important; }
.cpd-source.active { border-color: #2f9e44 !important; box-shadow: 0 0 0 1px #2f9e44; background: #f4fcf5 !important; }
.cpd-source img, .cpd-source-ph {
  width: 34px; height: 34px;
  border-radius: 8px;
  object-fit: contain;
  background: #f1f3f5;
  display: flex; align-items: center; justify-content: center;
  color: #adb5bd;
  flex-shrink: 0;
}
.cpd-source-text { display: flex; flex-direction: column; min-width: 0; }
/* Nom sur deux lignes au plus (pas coupé au milieu d'un mot court). */
.cpd-source-text strong {
  display: -webkit-box;
  -webkit-line-clamp: 2;
  -webkit-box-orient: vertical;
  overflow: hidden;
  overflow-wrap: anywhere;
  line-height: 1.25;
}
.cpd-source-text small { color: #777; }
.cpd-products {
  background: #fff;
  border: 1px solid var(--border);
  border-radius: 10px;
  max-height: 260px;
  overflow-y: auto;
}
.cpd-product {
  display: flex;
  align-items: center;
  gap: 0.6rem;
  padding: 0.45rem 0.75rem;
  cursor: pointer;
  margin: 0;
}
.cpd-product + .cpd-product { border-top: 1px solid #f1f3f5; }
.cpd-product.off { opacity: 0.5; }
.cpd-product input { width: 18px !important; height: 18px !important; min-height: 0 !important; margin: 0 !important; accent-color: #2f9e44; flex-shrink: 0; }
.cpd-product img, .cpd-product-ph {
  width: 30px; height: 30px;
  border-radius: 6px;
  object-fit: cover;
  background: #f1f3f5;
  display: flex; align-items: center; justify-content: center;
  color: #ced4da;
  flex-shrink: 0;
}
.cpd-product-name { flex: 1; min-width: 0; overflow: hidden; text-overflow: ellipsis; white-space: nowrap; }
.cpd-product-price { font-weight: 700; color: #2b8a3e; white-space: nowrap; }
.cpd-tag { background: #fff4e6; color: #d9480f; font-size: 0.72rem; font-weight: 700; padding: 0.1rem 0.45rem; border-radius: 999px; white-space: nowrap; }
.cpd-modes { display: grid; grid-template-columns: 1fr 1fr; gap: 0.6rem; }
.cpd-mode {
  display: flex !important;
  align-items: flex-start;
  gap: 0.6rem;
  text-align: left;
  background: #fff !important;
  color: inherit !important;
  border: 1.5px solid var(--border) !important;
  border-radius: 10px;
  padding: 0.75rem 0.85rem !important;
  font-weight: 400 !important;
}
.cpd-mode .v-icon { color: #2f9e44; margin-top: 0.1rem; }
.cpd-mode span { display: flex; flex-direction: column; gap: 0.2rem; }
.cpd-mode small { color: #666; line-height: 1.35; }
.cpd-mode.active { border-color: #2f9e44 !important; box-shadow: 0 0 0 1px #2f9e44; background: #f4fcf5 !important; }
.cpd-mode.danger .v-icon { color: #e03131; }
.cpd-mode.danger.active { border-color: #e03131 !important; box-shadow: 0 0 0 1px #e03131; background: #fff5f5 !important; }
.cpd-stock { display: flex; align-items: center; gap: 0.5rem; margin: 0.9rem 0 0; cursor: pointer; color: #444; }
.cpd-stock input { width: 18px !important; height: 18px !important; min-height: 0 !important; margin: 0 !important; accent-color: #2f9e44; }
.cpd-hint { color: #d9480f; font-size: 0.88rem; margin: 0.7rem 0 0; }
.cpd-error { color: #b00020; font-weight: 600; margin: 0.8rem 0 0; }
.cpd-done { text-align: center; padding: 1.2rem 0.5rem; }
.cpd-done-title { font-size: 1.2rem; font-weight: 800; margin: 0.4rem 0; }
.cpd-done-line { color: #555; margin-top: 0.35rem; }
.cpd-warn { color: #d9480f; }
.cpd-foot {
  display: flex;
  justify-content: flex-end;
  gap: 0.5rem;
  padding: 0.9rem 1.4rem;
  border-top: 1px solid var(--border);
  background: #fff;
}
.cpd-foot button { display: flex; align-items: center; gap: 0.4rem; }
@media (max-width: 600px) {
  .cpd-modes { grid-template-columns: 1fr; }
  .cpd-flow { grid-template-columns: 1fr; justify-items: center; }
  .cpd-flow > .cpd-sources, .cpd-target { width: 100%; }
  .cpd-arrow { transform: rotate(90deg); }
}
</style>
