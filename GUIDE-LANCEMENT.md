# 🚀 Guide de lancement — Caisse Twirling Club Belfortain

Ce guide explique **comment démarrer l'application** et ce qu'il se passe, en mots simples.

---

## C'est quoi cette application ?

Une **caisse enregistreuse** qui tourne sur votre PC. Elle sert à :
- vendre des produits (crêpes, café…),
- imprimer un ticket sur l'imprimante,
- suivre les ventes et les statistiques.

Elle fonctionne **en local** (sur votre PC), sans internet. On peut aussi l'utiliser **depuis un téléphone** connecté au même Wi-Fi.

Toute l'application tient dans **un seul fichier**, `TicketTwirling.exe` : rien à installer (ni Python, ni Node.js). Il contient :
1. **Le serveur** (le « cerveau ») : gère les données et **envoie les tickets à l'imprimante**.
2. **L'interface** (les « écrans ») : ce que vous voyez et cliquez, dans la fenêtre de l'application.

Les données sont dans le dossier `backend` (`pos.db`, images dans `uploads`).

---

## ✅ Méthode simple : le lanceur (recommandé)

1. Double-cliquez sur **`Lancer-POS.bat`** (dans le dossier `pos-app`).
2. La **première fois**, Windows demande une autorisation (pare-feu) → cliquez **Oui**.
3. L'application s'ouvre dans **sa propre fenêtre**, avec le logo du club, comme un logiciel classique.
4. Si vous relancez l'application alors qu'elle est déjà ouverte, sa fenêtre revient simplement au premier plan.
5. **Première fois** : cliquez **« Créer un compte admin »**, choisissez votre pseudo + mot de passe.
   Vous obtenez votre **boutique** (événements, produits, caissiers). Ensuite, connectez-vous normalement.

Tout passe par **un seul serveur, un seul port (8000)** : l'interface ET l'impression.

Pour **fermer** l'application : fermez sa fenêtre. Les téléphones ne peuvent plus se connecter tant qu'elle est fermée.

Après la première ouverture, l'application apparaît dans **Panneau de configuration → Programmes et fonctionnalités** (et dans **Paramètres → Applications**), avec son logo. Pour la **désinstaller**, choisissez-la puis cliquez **Désinstaller** :
- l'application est retirée de la liste et ses réglages d'affichage sont effacés ;
- on vous demande si vous voulez aussi supprimer le programme `TicketTwirling.exe` ;
- vos **données** (ventes, produits, comptes, images du dossier `backend`) sont **toujours conservées**.

> Fermez d'abord la fenêtre de l'application : sinon, la désinstallation vous le demande.

> 💡 Si rien ne s'imprime, vérifiez que l'imprimante est allumée et bien choisie dans
> **Paramètres → Configuration → Imprimante** (le réglage est mémorisé par compte).

---

## ⬆️ Mettre à jour l'application

En haut de la fenêtre, à côté de **—** (réduire), **▢** (agrandir) et **✕** (fermer), se trouve le bouton **« Mettre à jour »**. Quand une nouvelle version est publiée, il devient bleu (« Mise à jour X disponible »).

En cliquant dessus :
1. l'application vérifie s'il existe une nouvelle version (connexion Internet nécessaire) et affiche ses nouveautés ;
2. si vous acceptez, elle fait une **copie de sécurité** de la base dans `backend/sauvegardes/` (les 10 dernières sont gardées) ;
3. elle télécharge la nouvelle version et la **vérifie** (taille, empreinte, démarrage) avant de toucher à quoi que ce soit ;
4. elle remplace `TicketTwirling.exe` et **redémarre toute seule**.

Les **données du PC restent les mêmes** (ventes, produits, comptes, images, imprimante) : seul le programme change. Si une étape échoue (pas d'Internet, fichier abîmé…), rien n'est modifié et la version actuelle continue de fonctionner.

**Publier une nouvelle version** (sur le PC où l'on modifie le code) : augmentez le numéro `version` dans `backend/Cargo.toml` (par ex. 1.0.0 → 1.0.1), puis double-cliquez sur **`Publier.bat`**. Il faut Node.js, Rust et GitHub CLI (`gh`, connecté au compte). L'exe est publié dans les « Releases » du dépôt GitHub.

---

## 🖥️🖥️ Deux caisses (ou plus) : une seule base de données

Toutes les caisses partagent les mêmes produits, le même stock et les mêmes ventes, en temps réel.

- **Caisse principale** (PC 1) : elle garde la base de données. Elle doit rester allumée, TicketTwirling ouvert, pendant toute la vente.
- **Caisse secondaire** (PC 2) : elle utilise la base de la caisse principale.

**Imprimantes : au choix.** Une imprimante sur chaque PC, ou les deux sur le même PC, principal ou secondaire. Chaque caisse peut imprimer sur n'importe quelle imprimante branchée sur l'un des PC. Dans **Paramètres**, les imprimantes sont regroupées par PC, par exemple « EPSON TM-T20III Receipt (sur CAISSE-2) ». **Par défaut, chaque caisse imprime sur l'imprimante à tickets branchée sur elle.** La page « Caisse » (bouton en haut) montre aussi les imprimantes de chaque PC.

**Mise en place (une seule fois) :**
1. Installez TicketTwirling sur les deux PC, à la **même version**, et branchez chaque imprimante sur son PC.
2. Mettez les deux PC sur le **même réseau** (même box ou même routeur, en Wi-Fi ou par câble). Internet n'est pas nécessaire.
3. Sur la caisse principale, lancez l'application une fois avec `Lancer-POS.bat` : il autorise le pare-feu. Si Windows le demande, acceptez l'accès pour les réseaux privés.
4. Sur le PC 2, cliquez sur **« Caisse principale »** dans la barre de titre, en haut à droite, puis sur **« Rechercher la caisse principale »** et **« Se connecter »**. Si la recherche ne trouve rien, tapez l'adresse affichée sur la page « Caisse » de la caisse principale, par exemple `192.168.1.20`.
5. Sur le PC 2, connectez-vous avec un compte de la caisse principale. Son imprimante est déjà choisie ; pour en prendre une autre, allez dans **Paramètres**.

Le bouton de la barre de titre indique l'état : **● Caisse secondaire** en vert si elle est connectée, **Caisse principale injoignable** en rouge si la principale ne répond pas. Dans ce dernier cas, la caisse 2 ne peut pas vendre : vérifiez que la principale est allumée et sur le même réseau. Elle se reconnecte toute seule.

Les données propres au PC 2 ne sont ni modifiées ni effacées : elles reviennent si on le repasse en caisse principale, depuis la même page.

**Mise à jour :** sur chaque PC, le bouton « Mettre à jour » remplace seulement le programme. La base de données et les réglages de ce PC restent en place, dans son dossier `backend` : `pos.db`, images, `caisse.json` (principale ou secondaire), `imprimante-caisse.json`. Mettez à jour les deux caisses pour qu'elles gardent la même version.

---

## 🎤 Saisie vocale (bêta)

Dans **Caisse**, deux boutons marqués **BÊTA** :

- **Ajouter en vocal** (à côté de « Nouveau produit ») : dites par exemple
  « *1 Fanta à 1 euro avec 3 de stock, 3 Coca à 1 euro et un stock de 3* ».
- **Vocal** (à côté de « Panier client ») : dites ce que prend le client, par exemple
  « *2 Coca, 1 Fanta et 3 crêpes, un café offert* ».

L'écoute continue tant que vous n'avez pas cliqué **« J'ai fini »** (même si vous faites une pause) ;
« Annuler » arrête sans rien analyser.
Un **aperçu** s'affiche toujours avant d'ajouter quoi que ce soit :

- une information non dite (prix, stock, quantité) est mise par défaut (0, ou 1 pour une quantité)
  avec un **?** jaune à côté ;
- vous corrigez à la main, ou vous reparlez (« Compléter en vocal » / « Redire ») ;
- vous pouvez aussi écrire la phrase au lieu de parler.

**Réglage (une fois, par un administrateur)** : il faut une connexion Internet et une clé **gratuite** Gemini
(Google), créée sur <https://aistudio.google.com/apikey>, à coller dans **Paramètres → Saisie vocale**.
La clé reste sur la caisse principale (les caisses secondaires passent par elle). Si la variable
`GEMINI_API_KEY` existe déjà sur le PC, elle est utilisée automatiquement.

> La version gratuite de Gemini limite le nombre de demandes par minute : largement assez pour une buvette,
> mais si un message « limite atteinte » apparaît, attendez quelques secondes.

## 🔄 Passer de l'ancienne version (web) à l'application

Vos données sont **reprises telles quelles** : mêmes ventes, produits, événements, comptes, mots de passe et images. Rien n'est supprimé.

- **Mise à jour dans le même dossier** (`git pull`, ou nouveaux fichiers copiés par-dessus) : l'application lit directement `backend/pos.db`. À la première ouverture, elle en fait une copie de sécurité dans `backend/sauvegardes/pos-avant-application.db`.
- **Nouveau dossier** (nouveau téléchargement) : à la première ouverture, l'application cherche les données de l'ancienne version (Bureau, Documents, Téléchargements, dossiers voisins) et propose de les **copier**. Si elle ne les trouve pas, vous pouvez choisir le dossier vous-même. L'ancien dossier n'est jamais modifié.

Reconnectez-vous une fois dans la fenêtre de l'application, avec les mêmes identifiants qu'avant.

Une fois l'application vérifiée, vous pouvez supprimer ce qui ne servait qu'à l'ancienne version : les dossiers `backend/.venv` et `frontend/node_modules` (environ 200 Mo), et, si rien d'autre ne s'en sert, Python et Node.js.

---

## 📱 Utiliser depuis un téléphone (même Wi-Fi)

Le pare-feu est déjà ouvert par le lanceur (étape 2 ci-dessus). Ensuite :

**Le plus simple : le QR code.**
1. Sur le PC, ouvrez l'app et allez dans **Paramètres → Configuration**.
2. Section **« Ouvrir sur téléphone (QR code) »** : scannez le QR code avec l'appareil
   photo du téléphone (connecté au **même Wi-Fi**). L'app s'ouvre toute seule.
3. Connectez-vous (mêmes identifiants que sur le PC).

**À la main (si besoin) :**
1. Sur le PC, tapez `ipconfig`, notez **« Adresse IPv4 »** (ex. `192.168.1.12`).
2. Sur le téléphone, allez sur **`http://192.168.1.12:8000`**.

> L'impression se fait toujours par le PC (c'est lui qui a l'imprimante).

---

## 🛠️ Méthode manuelle (si le `.bat` ne marche pas)

Double-cliquez simplement sur **`TicketTwirling.exe`** : l'application s'ouvre.

> Si la fenêtre ne peut pas s'ouvrir (composant WebView2 absent, très rare sous Windows 10 et 11),
> un message propose d'utiliser l'application dans le navigateur, sur **http://localhost:8000**.

> Si un message indique que le port 8000 est déjà utilisé, un autre programme occupe ce port.
>
> Après une modification du code, reconstruisez l'exe avec **`Construire.bat`**
> (il faut alors Node.js et Rust sur ce PC).

---

## Avec quelles technologies, et pourquoi ?

| Partie | Technologie | Pourquoi |
|--------|-------------|----------|
| Application | **Rust + WebView2** | Un seul petit fichier `.exe` qui ouvre une vraie fenêtre, démarre instantanément et consomme peu de mémoire. |
| Base de données | **SQLite** | Un seul fichier (`pos.db`), aucune installation, idéal en local. |
| Interface | **Vue.js + Vuetify** | Pour des écrans modernes et qui s'adaptent au téléphone. |
| Impression | **ESC/POS + spouleur Windows** | Envoie le ticket **directement** à l'imprimante, sans fenêtre « Imprimer ». |

---

## Comptes et sécurité

- Les comptes se créent **dans l'application** (page « Créer un compte admin »), plus aucun mot de passe écrit dans un fichier.
- Chaque **admin** gère sa propre boutique et ses **caissiers** (Paramètres → Caissiers).
- Chacun change son mot de passe dans **Paramètres → Mon compte**.
- Les mots de passe ne sont jamais stockés en clair (ils sont « hachés »).
