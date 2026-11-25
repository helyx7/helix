(() => {
  "use strict";

  const root = document.getElementById("root");
  const state = {
    user: null,
    view: "today",
    timer: null,
    stream: null,
    offlineTimer: null,
    toastTimer: null,
    networkListeners: false,
    serverOnline: true,
    categories: null,
    events: [],
    taskFilter: "active",
    taskQuery: "",
    reviewSeen: new Set(),
  };
  const PWA_CACHE_VERSION = "helix-shell-v11";

  const icons = {
    helix: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M6 4v16M18 4v16M6 12h12" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>',
    today: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><rect x="3.5" y="4.5" width="17" height="16" rx="2.5" stroke="currentColor" stroke-width="1.7"/><path d="M7.5 2.8v3.4M16.5 2.8v3.4M3.8 9h16.4M8 13h3M8 16.5h6" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>',
    tasks: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="m4 6.5 1.7 1.7L8.5 5M11 6.5h9M4 13l1.7 1.7 2.8-3.2M11 13h9M4 19l1.7 1.7 2.8-3.2M11 19h9" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    calendar: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><rect x="3.5" y="4.5" width="17" height="16" rx="2.5" stroke="currentColor" stroke-width="1.7"/><path d="M7.5 2.8v3.4M16.5 2.8v3.4M3.8 9h16.4M8 12.5h2M14 12.5h2M8 16h2" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>',
    inbox: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M4.2 5.5h15.6v13H4.2z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/><path d="M4.5 13h4l1.2 2h4.6l1.2-2h4" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/></svg>',
    documents: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M6 3.5h8l4 4v13H6z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/><path d="M14 3.8v4h4M9 12h6M9 15.5h6" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>',
    notes: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M5 4h14v16H5zM8 8h8M8 11.5h8M8 15h5" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/><path d="m15.2 18.5 4.1-4.1" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>',
    settings: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M12 8.5a3.5 3.5 0 1 0 0 7 3.5 3.5 0 0 0 0-7Z" stroke="currentColor" stroke-width="1.7"/><path d="m19.4 13.5 1.1.8-1.4 2.4-1.3-.5a7.5 7.5 0 0 1-1.7 1l-.2 1.4h-2.8l-.2-1.4a7.5 7.5 0 0 1-1.7-1l-1.3.5-1.4-2.4 1.1-.8a7 7 0 0 1 0-2l-1.1-.8 1.4-2.4 1.3.5a7.5 7.5 0 0 1 1.7-1l.2-1.4h2.8l.2 1.4a7.5 7.5 0 0 1 1.7 1l1.3-.5 1.4 2.4-1.1.8a7 7 0 0 1 0 2Z" transform="translate(-1.7 -1.5)" stroke="currentColor" stroke-width="1.4" stroke-linejoin="round"/></svg>',
    more: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><circle cx="5" cy="12" r="1.2" fill="currentColor"/><circle cx="12" cy="12" r="1.2" fill="currentColor"/><circle cx="19" cy="12" r="1.2" fill="currentColor"/></svg>',
    add: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M12 5v14M5 12h14" stroke="currentColor" stroke-width="1.9" stroke-linecap="round"/></svg>',
    sync: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M20 7v5h-5M4 17v-5h5" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/><path d="M6.2 9a6.5 6.5 0 0 1 10.9-2L20 9M4 15l2.9 2a6.5 6.5 0 0 0 10.9-2" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    check: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="m5 12.5 4.3 4L19 7" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    search: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><circle cx="10.8" cy="10.8" r="6.8" stroke="currentColor" stroke-width="1.7"/><path d="m16 16 4.5 4.5" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>',
    close: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="m6 6 12 12M18 6 6 18" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/></svg>',
  };

  const esc = (value) =>
    String(value ?? "").replace(/[&<>"']/g, (character) => ({
      "&": "&amp;",
      "<": "&lt;",
      ">": "&gt;",
      '"': "&quot;",
      "'": "&#39;",
    })[character]);

  async function api(path, options = {}) {
    const headers = { ...(options.headers || {}) };
    if (options.body !== undefined) headers["Content-Type"] = "application/json";
    let response;
    try {
      response = await fetch(path, {
        credentials: "same-origin",
        ...options,
        headers,
      });
    } catch (cause) {
      const failure = new Error("Le serveur Helix ne répond pas. Vérifie Tailscale et que l’hôte est allumé.");
      failure.offline = true;
      failure.cause = cause;
      setServerOnline(false);
      throw failure;
    }
    if ([502, 503, 504].includes(response.status)) {
      const failure = new Error("Le serveur Helix ne répond pas. Vérifie Tailscale et que l’hôte est allumé.");
      failure.offline = true;
      setServerOnline(false);
      throw failure;
    }
    setServerOnline(true);
    if (response.status === 401) {
      const failure = new Error("La session a expiré. Connecte-toi à nouveau.");
      failure.unauthorized = true;
      if (state.user) showLogin(failure.message);
      throw failure;
    }
    const contentType = response.headers.get("content-type") || "";
    const payload = contentType.includes("json")
      ? await response.json()
      : await response.text();
    if (!response.ok) {
      throw new Error(
        typeof payload === "object" && payload?.error
          ? payload.error
          : `La demande a échoué (${response.status}). Réessaie.`,
      );
    }
    return payload;
  }

  function toast(message) {
    const node = document.getElementById("helixToast");
    if (!node) return;
    node.textContent = message;
    node.classList.add("is-visible");
    clearTimeout(state.toastTimer);
    state.toastTimer = setTimeout(() => node.classList.remove("is-visible"), 3400);
  }

  function showLogin(message = "") {
    if (state.timer) clearInterval(state.timer);
    if (state.offlineTimer) clearInterval(state.offlineTimer);
    if (state.stream) state.stream.close();
    state.user = null;
    root.innerHTML = `
      <main class="login-shell">
        <form class="login-panel" id="loginForm" aria-labelledby="loginTitle">
          <div class="brand">
            <span class="brand-mark">${icons.helix}</span>
            <span><span class="brand-name">Helix</span><span class="brand-caption">Ton espace de travail personnel</span></span>
          </div>
          <h1 id="loginTitle">Heureux de te revoir.</h1>
          <p>Connecte-toi pour retrouver tes cours, tâches et documents.</p>
          <label class="login-field">Nom d'utilisateur
            <input name="username" autocomplete="username" required autofocus>
          </label>
          <label class="login-field">Mot de passe
            <input name="password" type="password" autocomplete="current-password" required>
          </label>
          <div class="login-error" id="loginError" role="alert">${esc(message)}</div>
          <button class="btn btn-primary" type="submit">Ouvrir Helix</button>
        </form>
      </main>`;
    const form = document.getElementById("loginForm");
    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      const button = form.querySelector("button[type=submit]");
      const error = document.getElementById("loginError");
      button.disabled = true;
      button.textContent = "Connexion…";
      error.textContent = "";
      const values = new FormData(form);
      try {
        const result = await api("/api/login", {
          method: "POST",
          body: JSON.stringify({
            username: values.get("username"),
            password: values.get("password"),
          }),
        });
        state.user = { username: result.user };
        await showApp();
      } catch (failure) {
        if (failure.offline) {
          showOffline(failure.message);
          return;
        }
        error.textContent = failure.message.includes("identifiants")
          ? "Nom d'utilisateur ou mot de passe incorrect."
          : failure.message;
        button.disabled = false;
        button.textContent = "Ouvrir Helix";
      }
    });
  }

  function setServerOnline(online) {
    state.serverOnline = online;
    if (!online && state.stream) {
      state.stream.close();
      state.stream = null;
    }
    const banner = document.getElementById("offlineBanner");
    if (banner) banner.hidden = online;
  }

  function showOffline(message) {
    if (state.timer) clearInterval(state.timer);
    if (state.stream) state.stream.close();
    state.stream = null;
    state.user = null;
    setServerOnline(false);
    root.innerHTML = `
      <main class="offline-shell">
        <section class="offline-panel" aria-labelledby="offlineTitle">
          <div class="offline-mark" aria-hidden="true">${icons.helix}</div>
          <p class="offline-kicker">Connexion à la maison</p>
          <h1 id="offlineTitle">Helix est hors ligne</h1>
          <p class="offline-lead">Le serveur ne répond pas. Tes données restent sur le serveur à la maison; rien n’a été supprimé.</p>
          <div class="offline-reason" id="offlineReason">${esc(message || "L’app ne peut pas joindre le serveur pour le moment.")}</div>
          <div class="offline-steps">
            <strong>À vérifier sur ton Android</strong>
            <ol>
              <li>Ouvre <b>Tailscale</b>, connecte-toi au même tailnet que le serveur et vérifie « Connected ».</li>
              <li>Vérifie que l’ordinateur ou le Raspberry Pi qui héberge Helix est allumé.</li>
              <li>Réessaie. Tes tâches et documents réapparaîtront dès que le serveur répond.</li>
            </ol>
          </div>
          <button class="btn btn-primary offline-retry" type="button" onclick="HelixUI.retryConnection(this)">Réessayer</button>
          <p class="offline-note">L’app garde son écran installable hors ligne, mais ne montre pas de données périmées.</p>
        </section>
      </main>`;
    if (state.offlineTimer) clearInterval(state.offlineTimer);
    state.offlineTimer = setInterval(() => retryConnection(), 60000);
  }

  async function retryConnection(button) {
    const previous = button?.textContent;
    if (button) {
      button.disabled = true;
      button.textContent = "Vérification…";
    }
    try {
      const healthOptions = { cache: "no-store" };
      if (typeof AbortSignal !== "undefined" && typeof AbortSignal.timeout === "function") {
        healthOptions.signal = AbortSignal.timeout(5000);
      }
      const health = await fetch("/healthz", healthOptions);
      if (!health.ok) throw new Error("Le serveur répond, mais Helix n’est pas prêt.");
      const user = await api("/api/me");
      state.user = user;
      if (state.offlineTimer) clearInterval(state.offlineTimer);
      state.offlineTimer = null;
      state.reviewSeen.clear();
      await showApp();
      toast("Helix est reconnecté.");
    } catch (failure) {
      if (failure.unauthorized) {
        showLogin("Ta session a expiré. Connecte-toi à nouveau.");
        return;
      }
      setServerOnline(false);
      const reason = document.getElementById("offlineReason");
      if (reason) reason.textContent = failure.message || "Le serveur ne répond toujours pas.";
      if (button) {
        button.disabled = false;
        button.textContent = previous || "Réessayer";
      }
    }
  }

  function navButton(view, label, icon, extra = "") {
    return `<button class="nav-link" type="button" data-view="${view}" aria-current="${state.view === view ? "page" : "false"}" ${extra}>${icons[icon]}<span>${label}</span></button>`;
  }

  async function showApp() {
    if (state.offlineTimer) clearInterval(state.offlineTimer);
    state.offlineTimer = null;
    setServerOnline(true);
    root.innerHTML = `
      <div class="app-shell">
        <aside class="side-rail" aria-label="Navigation principale">
          <div class="brand">
            <span class="brand-mark">${icons.helix}</span>
            <span><span class="brand-name">Helix</span><span class="brand-caption">Ton espace de travail</span></span>
          </div>
          <div class="nav-section">
            <div class="nav-label">Organiser</div>
            ${navButton("today", "Aujourd'hui", "today")}
            ${navButton("tasks", "Tâches", "tasks")}
            ${navButton("calendar", "Calendrier", "calendar")}
            ${navButton("inbox", "Boîte de réception", "inbox")}
          </div>
          <div class="nav-section">
            <div class="nav-label">Retrouver</div>
            ${navButton("documents", "Documents", "documents")}
            ${navButton("notes", "Notes", "notes")}
            ${navButton("settings", "Réglages", "settings")}
          </div>
          <div class="nav-spacer"></div>
          <div class="sidebar-foot">
            <div class="account-line">
              <span class="account-avatar" aria-hidden="true">${esc((state.user?.username || "H").slice(0, 1).toUpperCase())}</span>
              <span class="account-copy">
                <span class="account-name">${esc(state.user?.username || "Compte Helix")}</span>
                <span class="account-status">Données synchronisées chez toi</span>
              </span>
            </div>
            <button class="logout-button" type="button" onclick="HelixUI.logout()">Se déconnecter</button>
          </div>
        </aside>
        <header class="mobile-topbar">
          <div class="brand">
            <span class="brand-mark">${icons.helix}</span>
            <span class="brand-name">Helix</span>
          </div>
          <button class="btn btn-primary btn-small" type="button" onclick="HelixUI.openTaskComposer()">${icons.add}<span>Nouvelle tâche</span></button>
        </header>
        <main class="app-main">
          <div class="offline-banner" id="offlineBanner" role="status" hidden>
            <span><strong>Serveur inaccessible.</strong> Vérifie Tailscale ou l’ordinateur qui héberge Helix.</span>
            <button class="btn btn-small" type="button" onclick="HelixUI.retryConnection(this)">Réessayer</button>
          </div>
          <div class="page-main"><div class="page-view" id="pageView"><div class="skeleton" aria-label="Chargement de Helix"></div></div></div>
        </main>
        <nav class="mobile-nav" aria-label="Navigation mobile">
          ${navButton("today", "Aujourd'hui", "today")}
          ${navButton("tasks", "Tâches", "tasks")}
          ${navButton("calendar", "Agenda", "calendar")}
          ${navButton("inbox", "Boîte", "inbox")}
          <button type="button" data-more aria-label="Plus de pages">${icons.more}<span>Plus</span></button>
        </nav>
        <dialog id="overdueDialog" aria-labelledby="overdueTitle"></dialog>
        <dialog id="taskComposer" aria-labelledby="taskComposerTitle"></dialog>
        <dialog id="moreDialog" class="more-options" aria-label="Autres pages"></dialog>
        <div class="toast" id="helixToast" role="status" aria-live="polite"></div>
      </div>`;

    root.querySelectorAll("[data-view]").forEach((button) => {
      button.addEventListener("click", () => navigate(button.dataset.view));
    });
    root.querySelector("[data-more]").addEventListener("click", openMoreMenu);
    document.getElementById("overdueDialog").addEventListener("cancel", (event) => {
      event.preventDefault();
      deferOverdueReview();
    });
    document.getElementById("taskComposer").addEventListener("cancel", () => {});
    if (!state.networkListeners) {
      window.addEventListener("offline", () => setServerOnline(false));
      window.addEventListener("online", () => retryConnection());
      state.networkListeners = true;
    }

    navigate(state.view || "today");
    if (state.timer) clearInterval(state.timer);
    state.timer = setInterval(() => {
      if (document.visibilityState === "visible") {
        if (state.serverOnline) {
          refresh();
          checkOverdueTasks();
        } else {
          retryConnection();
        }
      }
    }, 60000);
    if (state.stream) state.stream.close();
    state.stream = new EventSource("/api/stream");
    state.stream.addEventListener("refresh", () => {
      refresh();
      checkOverdueTasks();
    });
    checkOverdueTasks();
  }

  function navigate(view) {
    if (view === "more") return openMoreMenu();
    state.view = view;
    root.querySelectorAll("[data-view]").forEach((button) => {
      const active = button.dataset.view === view;
      button.setAttribute("aria-current", active ? "page" : "false");
    });
    refresh();
  }

  async function refresh() {
    const loaders = {
      today: viewToday,
      tasks: viewTasks,
      calendar: viewCalendar,
      inbox: viewInbox,
      documents: viewDocuments,
      notes: viewNotes,
      settings: viewSettings,
    };
    try {
      await (loaders[state.view] || viewToday)();
    } catch (failure) {
      renderError(failure);
    }
  }

  function pageHeader(title, description, actions = "") {
    return `<header class="page-head">
      <div><h1>${title}</h1><p class="page-subtitle">${description}</p></div>
      ${actions ? `<div class="page-actions">${actions}</div>` : ""}
    </header>`;
  }

  function isOverdue(task) {
    return task.status === "open" && task.due_at && new Date(task.due_at).getTime() < Date.now();
  }

  function sameDay(a, b) {
    if (!a || !b) return false;
    const left = new Date(a);
    const right = new Date(b);
    return left.getFullYear() === right.getFullYear()
      && left.getMonth() === right.getMonth()
      && left.getDate() === right.getDate();
  }

  function startOfLocalDay(date) {
    return new Date(date.getFullYear(), date.getMonth(), date.getDate());
  }

  function formatDate(value, options = {}) {
    if (!value) return "";
    const date = new Date(value);
    if (Number.isNaN(date.getTime())) return String(value);
    const formatOptions = {
      day: "numeric",
      month: "short",
      hour: "2-digit",
      minute: "2-digit",
      ...options,
    };
    if (formatOptions.dateOnly) {
      delete formatOptions.dateOnly;
      delete formatOptions.hour;
      delete formatOptions.minute;
    }
    return new Intl.DateTimeFormat("fr-CH", formatOptions).format(date);
  }

  function formatDay(value) {
    if (!value) return "";
    const date = new Date(value);
    if (Number.isNaN(date.getTime())) return String(value);
    return new Intl.DateTimeFormat("fr-CH", {
      weekday: "long",
      day: "numeric",
      month: "long",
    }).format(date);
  }

  function localDateTimeValue(value) {
    if (!value) return "";
    const date = new Date(value);
    if (Number.isNaN(date.getTime())) return "";
    const local = new Date(date.getTime() - date.getTimezoneOffset() * 60000);
    return local.toISOString().slice(0, 16);
  }

  function rescheduleDateValue(value) {
    const existing = value ? new Date(value) : null;
    if (existing && existing.getTime() > Date.now()) return localDateTimeValue(existing);
    const tomorrow = new Date();
    tomorrow.setDate(tomorrow.getDate() + 1);
    tomorrow.setHours(9, 0, 0, 0);
    return localDateTimeValue(tomorrow);
  }

  function dateValueToIso(value) {
    const date = new Date(value);
    return Number.isNaN(date.getTime()) ? null : date.toISOString();
  }

  function taskTag(task) {
    if (task.status === "done") return '<span class="tag is-done">Terminée</span>';
    if (task.status === "dismissed") return '<span class="tag">Retirée</span>';
    if (task.status === "late") return '<span class="tag is-late">En retard · gardée</span>';
    if (isOverdue(task)) return '<span class="tag is-overdue">À décider</span>';
    if (task.due_at && sameDay(task.due_at, new Date())) return '<span class="tag">Aujourd’hui</span>';
    return '<span class="tag">À faire</span>';
  }

  function taskRow(task, context = "list") {
    const id = Number(task.id);
    const prefix = context === "review" ? "review" : "list";
    const active = task.status === "open" || task.status === "late";
    const review = context === "review";
    const due = task.due_at
      ? `<time datetime="${esc(task.due_at)}">${formatDate(task.due_at)}</time>`
      : '<span>Sans échéance</span>';
    const actions = active ? `
      <div class="task-actions">
        <button class="btn btn-small ${review ? "btn-primary" : ""}" type="button" onclick="HelixUI.taskAction(${id},'complete',this,'${prefix}')">${icons.check}<span>Terminée</span></button>
        ${review ? `<button class="btn btn-small" type="button" onclick="HelixUI.taskAction(${id},'keep_overdue',this,'${prefix}')">Garder en retard</button>` : ""}
        <button class="btn btn-small btn-quiet" type="button" onclick="HelixUI.toggleReschedule(${id},'${prefix}')">Reporter</button>
        <button class="btn btn-small btn-quiet" type="button" onclick="HelixUI.taskAction(${id},'dismiss',this,'${prefix}')" title="Retirer de Helix, sans supprimer l’élément source">Retirer de Helix</button>
      </div>
      <div class="reschedule-form" id="reschedule-${prefix}-${id}" hidden>
        <label>Nouvelle échéance
        <input id="reschedule-date-${prefix}-${id}" type="datetime-local" value="${rescheduleDateValue(task.due_at)}">
        </label>
        <button class="btn btn-primary btn-small" type="button" onclick="HelixUI.saveReschedule(${id},'${prefix}',this)">Enregistrer</button>
      </div>` : "";
    return `<article class="task-row ${isOverdue(task) ? "is-overdue" : ""} ${review ? "review-row" : ""}">
      ${active
        ? `<button class="task-mark" type="button" aria-label="Marquer « ${esc(task.title)} » comme terminée" onclick="HelixUI.taskAction(${id},'complete',this,'${prefix}')">${icons.check}</button>`
        : `<span class="task-mark" aria-hidden="true">${icons.check}</span>`}
      <div class="task-copy">
        <div class="task-title">${esc(task.title)}</div>
        <div class="task-meta">${taskTag(task)}${due}${task.category ? `<span>${esc(task.category)}</span>` : ""}</div>
        ${actions}
      </div>
    </article>`;
  }

  function eventRow(event, linkedItems = new Set()) {
    const time = event.all_day
      ? "Journée"
      : new Intl.DateTimeFormat("fr-CH", { hour: "2-digit", minute: "2-digit" }).format(new Date(event.start_at));
    const linked = event.item_id && linkedItems.has(event.item_id);
    return `<div class="event-row">
      <time class="event-time" datetime="${esc(event.start_at)}">${time}</time>
      <div class="event-copy">
        <div class="event-title">${esc(event.title)}</div>
        <div class="event-meta">${event.location ? `${esc(event.location)} · ` : ""}${esc(event.category || "Calendrier")}</div>
      </div>
      <button class="btn btn-small ${linked ? "btn-quiet" : ""}" type="button" ${linked ? "disabled" : `onclick="HelixUI.createTaskFromEvent(${Number(event.id)})"`}>${linked ? "Tâche liée" : "Créer une tâche"}</button>
    </div>`;
  }

  function itemRow(item, compact = false) {
    return `<article class="item-row" role="button" tabindex="0" onclick="HelixUI.openItem(${Number(item.id)})" onkeydown="if(event.key==='Enter'||event.key===' '){event.preventDefault();HelixUI.openItem(${Number(item.id)})}">
      <div class="item-copy">
        <div class="item-title">${esc(item.title)}</div>
        ${compact ? "" : `<div class="item-summary">${esc(item.summary || item.body_md || "Aucun aperçu disponible.").slice(0, 170)}</div>`}
        <div class="item-meta">
          <span class="tag">${esc(item.category || "À trier")}</span>
          <span class="tag">${esc(item.kind)}</span>
          ${item.due_at ? `<span class="tag ${isOverdue({status:"open",due_at:item.due_at}) ? "is-overdue" : ""}">${formatDate(item.due_at)}</span>` : ""}
        </div>
      </div>
    </article>`;
  }

  async function viewToday() {
    const page = document.getElementById("pageView");
    page.innerHTML = '<div class="skeleton" aria-label="Chargement de la vue du jour"></div>';
    const [dashboard, tasks, events, sources] = await Promise.all([
      api("/api/dashboard"),
      api("/api/tasks?view=active"),
      api("/api/events"),
      api("/api/sources"),
    ]);
    state.events = events;
    const now = new Date();
    const todayStart = startOfLocalDay(now);
    const tomorrow = new Date(todayStart);
    tomorrow.setDate(tomorrow.getDate() + 1);
    const weekEnd = new Date(todayStart);
    weekEnd.setDate(weekEnd.getDate() + 7);
    const needsDecision = tasks.filter(isOverdue);
    const late = tasks.filter((task) => task.status === "late");
    const dueToday = tasks.filter((task) =>
      task.status === "open" && task.due_at && sameDay(task.due_at, now) && !isOverdue(task),
    );
    const dueWeek = tasks.filter((task) => {
      if (task.status !== "open" || !task.due_at || isOverdue(task) || sameDay(task.due_at, now)) return false;
      const time = new Date(task.due_at).getTime();
      return time >= tomorrow.getTime() && time < weekEnd.getTime();
    });
    const unscheduled = tasks.filter((task) => task.status === "open" && !task.due_at);
    const todayEvents = events.filter((event) => sameDay(event.start_at, now));
    const sourceErrors = sources.filter((source) => source.enabled && source.last_status === "error");
    const sourceSummary = sourceErrors.length
      ? `${sourceErrors.length} source${sourceErrors.length === 1 ? "" : "s"} à vérifier`
      : `${sources.filter((source) => source.enabled).length} source${sources.filter((source) => source.enabled).length === 1 ? "" : "s"} connectée${sources.filter((source) => source.enabled).length === 1 ? "" : "s"}`;
    const latestSync = sources.map((source) => source.last_sync_at).filter(Boolean).sort().at(-1);
    const recent = dashboard.recent.slice(0, 5);
    const linkedItemIds = new Set(tasks.map((task) => task.item_id).filter(Boolean));
    const todayRows = [
      ...dueToday.map((task) => ({ type: "task", date: new Date(task.due_at), task })),
      ...todayEvents.map((event) => ({ type: "event", date: new Date(event.start_at), event })),
    ].sort((a, b) => a.date - b.date);

    page.innerHTML = `
      <header class="today-intro">
        <div class="today-intro-copy">
          <h1>Bonjour, ${esc(state.user?.username || "toi")}.</h1>
          <p>${formatDay(now)} · Voici ce qui mérite ton attention.</p>
        </div>
        <div class="page-actions">
          <button class="btn btn-primary" type="button" onclick="HelixUI.openTaskComposer()">${icons.add}<span>Nouvelle tâche</span></button>
          <button class="btn" type="button" onclick="HelixUI.syncAll(this)">${icons.sync}<span>Synchroniser</span></button>
        </div>
      </header>
      <nav class="overview-strip" aria-label="Résumé du jour">
        <button class="overview-cell ${needsDecision.length ? "is-danger" : ""}" type="button" onclick="HelixUI.navigate('tasks')">
          <span class="overview-label"><strong>À décider</strong><span>Échéances dépassées</span></span>
          <span class="overview-value">${needsDecision.length}</span>
        </button>
        <button class="overview-cell ${dueToday.length ? "is-alert" : ""}" type="button" onclick="HelixUI.navigate('tasks')">
          <span class="overview-label"><strong>Aujourd'hui</strong><span>Tâches à terminer</span></span>
          <span class="overview-value">${dueToday.length}</span>
        </button>
        <button class="overview-cell" type="button" onclick="HelixUI.navigate('calendar')">
          <span class="overview-label"><strong>Agenda</strong><span>Événements du jour</span></span>
          <span class="overview-value">${todayEvents.length}</span>
        </button>
      </nav>

      <div class="today-grid">
        <div class="today-primary">
          <section class="panel" aria-labelledby="reviewHeading">
            <header class="panel-header">
              <div><h2 class="panel-title" id="reviewHeading">À décider</h2><p class="panel-description">Choisis quoi faire des tâches dont la date est passée.</p></div>
              <span class="panel-count ${needsDecision.length ? "is-danger" : ""}">${needsDecision.length}</span>
            </header>
            <div class="list">${needsDecision.map((task) => taskRow(task, "review")).join("") || `<div class="empty-state"><strong>Rien à rattraper.</strong><p>Les tâches en retard et les échéances à venir apparaîtront ici.</p></div>`}</div>
          </section>

          <section class="panel" aria-labelledby="todayHeading">
            <header class="panel-header">
              <div><h2 class="panel-title" id="todayHeading">Aujourd'hui</h2><p class="panel-description">${dueToday.length + todayEvents.length} élément${dueToday.length + todayEvents.length === 1 ? "" : "s"} dans ton agenda.</p></div>
              <span class="panel-count">${dueToday.length + todayEvents.length}</span>
            </header>
            <div class="list">${todayRows.map((row) => row.type === "task" ? taskRow(row.task) : eventRow(row.event, linkedItemIds)).join("") || `
              <div class="empty-state"><strong>La journée est dégagée.</strong><p>Ajoute une tâche ou consulte ton calendrier pour préparer la suite.</p><button class="btn btn-small empty-action" type="button" onclick="HelixUI.openTaskComposer()">${icons.add}<span>Ajouter une tâche</span></button></div>`}</div>
          </section>

          <section class="panel" aria-labelledby="weekHeading">
            <header class="panel-header">
              <div><h2 class="panel-title" id="weekHeading">Les prochains jours</h2><p class="panel-description">Échéances des 7 prochains jours.</p></div>
              <span class="panel-count">${dueWeek.length}</span>
            </header>
            <div class="list">${dueWeek.map((task) => `<div class="week-row"><time class="week-date" datetime="${esc(task.due_at)}">${formatDate(task.due_at, { weekday: "short", day: "numeric", month: "short" })}</time><div class="week-copy"><strong>${esc(task.title)}</strong><span>${esc(task.category || "Sans catégorie")}</span></div>${taskRowAction(task)}</div>`).join("") || '<div class="empty-state"><strong>Aucune échéance cette semaine.</strong><p>Tu peux planifier une tâche sans date et la compléter plus tard.</p></div>'}</div>
          </section>
        </div>

        <aside class="today-secondary">
          <section class="panel" aria-labelledby="sourceHealthHeading">
            <header class="panel-header">
              <div><h2 class="panel-title" id="sourceHealthHeading">Synchronisation</h2><p class="panel-description">${latestSync ? `Dernière mise à jour · ${formatDate(latestSync)}` : "Pas encore de synchronisation"}</p></div>
              <span class="source-dot ${sourceErrors.length ? "is-error" : ""}" aria-label="${sourceErrors.length ? "Erreur de synchronisation" : "Sources disponibles"}"></span>
            </header>
            <div class="source-row"><div class="source-copy"><div class="source-name">${esc(sourceSummary)}</div><div class="source-status">${sourceErrors.length ? "Ouvre Réglages pour voir les erreurs." : "Prochaine mise à jour automatique selon le planning."}</div></div><button class="btn btn-small" type="button" onclick="HelixUI.navigate('settings')">Détails</button></div>
            ${sourceErrors.slice(0, 2).map((source) => `<div class="source-row"><span class="source-copy"><span class="source-name">${esc(source.name)}</span><span class="source-status is-error">${esc(source.last_error || "Échec de synchronisation")}</span></span></div>`).join("")}
          </section>

          <section class="panel" aria-labelledby="lateHeading">
            <header class="panel-header">
              <div><h2 class="panel-title" id="lateHeading">En retard · conservées</h2><p class="panel-description">Tu as choisi de les garder dans ta liste.</p></div>
              <span class="panel-count ${late.length ? "is-alert" : ""}">${late.length}</span>
            </header>
            <div class="list">${late.map((task) => taskRow(task)).join("") || '<div class="empty-state"><strong>Aucune tâche conservée en retard.</strong><p>Les tâches que tu gardes apparaîtront ici, jusqu’à ce que tu les termines ou les reportes.</p></div>'}</div>
          </section>

          <section class="panel" aria-labelledby="unscheduledHeading">
            <header class="panel-header"><div><h2 class="panel-title" id="unscheduledHeading">Sans échéance</h2><p class="panel-description">À placer quand tu auras choisi le bon moment.</p></div><span class="panel-count">${unscheduled.length}</span></header>
            <div class="list">${unscheduled.slice(0, 4).map((task) => taskRow(task)).join("") || '<div class="empty-state"><strong>Tout est planifié.</strong><p>Les tâches sans date resteront disponibles dans Tâches.</p></div>'}</div>
          </section>

          <section class="panel" aria-labelledby="recentHeading">
            <header class="panel-header"><div><h2 class="panel-title" id="recentHeading">Récemment reçu</h2><p class="panel-description">${dashboard.totals.items} éléments dans ton hub.</p></div><button class="btn btn-small btn-quiet" type="button" onclick="HelixUI.navigate('inbox')">Tout voir</button></header>
            <div class="activity-list">${recent.map((item) => itemRow(item, true)).join("") || '<p class="activity-empty">Aucun élément pour le moment.</p>'}</div>
            <div class="stats-line"><span><strong>${dashboard.totals.documents}</strong> documents</span><span><strong>${dashboard.totals.unread}</strong> non lus</span></div>
          </section>
        </aside>
      </div>`;
  }

  function taskRowAction(task) {
    if (task.status === "late") {
      return `<button class="btn btn-small btn-quiet" type="button" aria-label="Ouvrir les tâches" onclick="HelixUI.navigate('tasks')">Voir</button>`;
    }
    return `<button class="btn btn-small btn-quiet" type="button" aria-label="Ouvrir les tâches" onclick="HelixUI.navigate('tasks')">Voir</button>`;
  }

  async function viewTasks() {
    const page = document.getElementById("pageView");
    page.innerHTML = '<div class="skeleton" aria-label="Chargement des tâches"></div>';
    const [tasks, categories] = await Promise.all([
      api("/api/tasks?view=all"),
      state.categories ? Promise.resolve(state.categories) : api("/api/categories"),
    ]);
    state.categories = categories;
    state.allTasks = tasks;
    const actions = `<button class="btn btn-primary" type="button" onclick="HelixUI.openTaskComposer()">${icons.add}<span>Nouvelle tâche</span></button>`;
    page.innerHTML = `${pageHeader("Tâches", "Une liste claire, avec une décision explicite quand une échéance est dépassée.", actions)}
      <section class="panel">
        <div class="task-filters" role="group" aria-label="Filtrer les tâches">
          ${[
            ["active", "À faire"],
            ["review", "À décider"],
            ["late", "En retard"],
            ["done", "Terminées"],
            ["dismissed", "Retirées"],
          ].map(([key, label]) => `<button class="filter-tab" type="button" aria-pressed="${state.taskFilter === key}" onclick="HelixUI.setTaskFilter('${key}')">${label}<span> ${tasks.filter((task) => taskMatchesFilter(task, key)).length}</span></button>`).join("")}
        </div>
        <label class="search-bar">${icons.search}<span class="visually-hidden">Rechercher dans les tâches</span><input id="taskSearch" type="search" placeholder="Rechercher une tâche ou une catégorie…" value="${esc(state.taskQuery)}"></label>
        <div id="taskList" class="list"></div>
      </section>`;
    document.getElementById("taskSearch").addEventListener("input", (event) => {
      state.taskQuery = event.target.value;
      renderTaskList();
    });
    renderTaskList();
  }

  function taskMatchesFilter(task, filter) {
    if (filter === "active") return task.status === "open" || task.status === "late";
    if (filter === "review") return isOverdue(task);
    return task.status === filter;
  }

  function renderTaskList() {
    const target = document.getElementById("taskList");
    if (!target) return;
    const query = (state.taskQuery || "").trim().toLocaleLowerCase("fr");
    const tasks = (state.allTasks || []).filter((task) =>
      taskMatchesFilter(task, state.taskFilter)
      && (!query || `${task.title} ${task.category || ""}`.toLocaleLowerCase("fr").includes(query)),
    );
    if (!tasks.length) {
      const emptyText = state.taskFilter === "review"
        ? ["Aucune échéance à décider.", "Si une date passe, Helix te demandera quoi faire à la prochaine ouverture."]
        : state.taskFilter === "done"
          ? ["Aucune tâche terminée pour l’instant.", "Les tâches que tu marques comme terminées resteront consultables ici."]
          : state.taskFilter === "dismissed"
            ? ["Aucune tâche retirée.", "Retirer une tâche la masque seulement dans Helix ; la source reste intacte."]
            : ["Ta liste est vide.", "Ajoute une tâche, ou transforme un événement du calendrier en action concrète."];
      target.innerHTML = `<div class="empty-state"><strong>${emptyText[0]}</strong><p>${emptyText[1]}</p>${state.taskFilter === "active" ? `<button class="btn btn-primary empty-action" type="button" onclick="HelixUI.openTaskComposer()">${icons.add}<span>Créer une tâche</span></button>` : ""}</div>`;
      return;
    }
    target.innerHTML = tasks.map((task) => taskRow(task)).join("");
  }

  function setTaskFilter(filter) {
    state.taskFilter = filter;
    refresh();
  }

  async function checkOverdueTasks() {
    const dialog = document.getElementById("overdueDialog");
    if (!dialog || dialog.open) return;
    try {
      const tasks = await api("/api/tasks?view=review");
      const newTasks = tasks.filter((task) => !state.reviewSeen.has(task.id));
      if (!newTasks.length) return;
      newTasks.forEach((task) => state.reviewSeen.add(task.id));
      renderOverdueDialog(newTasks);
      dialog.showModal();
    } catch (failure) {
      if (!failure.offline) toast(`Impossible de vérifier les échéances : ${failure.message}`);
    }
  }

  function renderOverdueDialog(tasks) {
    const dialog = document.getElementById("overdueDialog");
    if (!dialog) return;
    dialog.innerHTML = `<div class="dialog-panel">
      <header class="dialog-head">
        <div><h2 id="overdueTitle">${tasks.length === 1 ? "Une date est passée." : `${tasks.length} dates sont passées.`}</h2><p>Pour chaque tâche, choisis une suite. Rien n’est supprimé de la source.</p></div>
        <button class="btn btn-icon btn-quiet" type="button" aria-label="Remettre à plus tard" onclick="HelixUI.deferOverdueReview()">${icons.close}<span>Plus tard</span></button>
      </header>
      <div class="dialog-body list">${tasks.map((task) => taskRow(task, "review")).join("")}</div>
      <footer class="dialog-footer"><span class="page-subtitle">Tu pourras revenir aux tâches à tout moment.</span><button class="btn btn-quiet" type="button" onclick="HelixUI.deferOverdueReview()">Décider plus tard</button></footer>
    </div>`;
  }

  function deferOverdueReview() {
    const dialog = document.getElementById("overdueDialog");
    if (dialog?.open) dialog.close();
  }

  async function updateOverdueDialog() {
    const dialog = document.getElementById("overdueDialog");
    if (!dialog?.open) return;
    const tasks = await api("/api/tasks?view=review");
    if (!tasks.length) {
      dialog.close();
      toast("Toutes les échéances ont une suite.");
      return;
    }
    renderOverdueDialog(tasks);
  }

  async function taskAction(id, action, button, context = "list") {
    const previous = button?.innerHTML;
    if (button) {
      button.disabled = true;
      button.textContent = "…";
    }
    try {
      let dueAt;
      if (action === "reschedule") {
        const input = document.getElementById(`reschedule-date-${context}-${id}`);
        dueAt = input?.value ? dateValueToIso(input.value) : null;
        if (!dueAt) throw new Error("Choisis une date et une heure.");
      }
      await api(`/api/tasks/${id}/action`, {
        method: "POST",
        body: JSON.stringify({ action, ...(dueAt ? { due_at: dueAt } : {}) }),
      });
      if (context === "review" && document.getElementById("overdueDialog")?.open) {
        await refresh();
        await updateOverdueDialog();
      } else {
        await refresh();
      }
      const messages = {
        complete: "Tâche terminée.",
        keep_overdue: "Tâche gardée dans « En retard ».",
        reschedule: "Nouvelle échéance enregistrée.",
        dismiss: "Tâche retirée de Helix. La source n’a pas été modifiée.",
      };
      toast(messages[action] || "Tâche mise à jour.");
    } catch (failure) {
      toast(failure.message);
      if (button) {
        button.disabled = false;
        button.innerHTML = previous;
      }
    }
  }

  function toggleReschedule(id, prefix) {
    const form = document.getElementById(`reschedule-${prefix}-${id}`);
    if (!form) return;
    form.hidden = !form.hidden;
    if (!form.hidden) document.getElementById(`reschedule-date-${prefix}-${id}`)?.focus();
  }

  async function saveReschedule(id, prefix, button) {
    return taskAction(id, "reschedule", button, prefix);
  }

  async function openTaskComposer(seed = {}) {
    const dialog = document.getElementById("taskComposer");
    if (!dialog) return;
    try {
      if (!state.categories) state.categories = await api("/api/categories");
      const categories = state.categories || [];
      const categoryOptions = categories.map((category) =>
        `<option value="${esc(category.name)}" ${seed.category === category.name ? "selected" : ""}>${esc(category.name)}</option>`,
      ).join("");
      dialog.innerHTML = `<form class="task-form" id="taskForm">
        <header class="task-form-head"><div><h2 id="taskComposerTitle">${seed.item_id ? "Créer une tâche depuis cet élément" : "Nouvelle tâche"}</h2><p>Ajoute une action, avec ou sans échéance.</p></div><button class="btn btn-icon btn-quiet" type="button" aria-label="Fermer" onclick="document.getElementById('taskComposer').close()">${icons.close}<span>Fermer</span></button></header>
        <label class="form-field">Tâche
          <input name="title" maxlength="240" required autofocus value="${esc(seed.title || "")}" placeholder="Ex. terminer le dossier de formation">
        </label>
        <div class="form-grid">
          <label class="form-field">Échéance (facultative)
            <input name="due_at" type="datetime-local" value="${localDateTimeValue(seed.due_at)}">
          </label>
          <label class="form-field">Catégorie
            <select name="category"><option value="">Sans catégorie</option>${categoryOptions}</select>
          </label>
        </div>
        <label class="form-field">Priorité
          <select name="priority"><option value="0">Normale</option><option value="1">Basse</option><option value="2">Importante</option><option value="3">Très importante</option></select>
        </label>
        <input name="item_id" type="hidden" value="${seed.item_id ? Number(seed.item_id) : ""}">
        <div class="form-actions"><button class="btn" type="button" onclick="document.getElementById('taskComposer').close()">Annuler</button><button class="btn btn-primary" type="submit">${icons.check}<span>Enregistrer la tâche</span></button></div>
      </form>`;
      dialog.showModal();
      const form = document.getElementById("taskForm");
      form.addEventListener("submit", async (event) => {
        event.preventDefault();
        const submit = form.querySelector('[type="submit"]');
        const values = new FormData(form);
        const body = {
          title: String(values.get("title") || "").trim(),
          due_at: values.get("due_at") ? dateValueToIso(values.get("due_at")) : null,
          category: values.get("category") || null,
          priority: Number(values.get("priority") || 0),
          ...(values.get("item_id") ? { item_id: Number(values.get("item_id")) } : {}),
        };
        submit.disabled = true;
        submit.textContent = "Enregistrement…";
        try {
          await api("/api/tasks", { method: "POST", body: JSON.stringify(body) });
          dialog.close();
          await refresh();
          toast("Tâche ajoutée.");
        } catch (failure) {
          toast(failure.message);
          submit.disabled = false;
          submit.innerHTML = `${icons.check}<span>Enregistrer la tâche</span>`;
        }
      });
    } catch (failure) {
      toast(`Le formulaire n’a pas pu s’ouvrir : ${failure.message}`);
    }
  }

  async function createTaskFromEvent(eventId) {
    const event = state.events.find((item) => item.id === eventId);
    if (!event) return toast("Événement introuvable. Actualise le calendrier.");
    await openTaskComposer({
      title: event.title,
      due_at: event.start_at,
      item_id: event.item_id,
      category: event.category,
    });
  }

  async function createTaskFromItem(itemId) {
    try {
      const detail = await api(`/api/items/${itemId}`);
      const item = detail.item;
      if (detail.tasks?.length) {
        navigate("tasks");
        return toast("Une tâche existe déjà pour cet élément.");
      }
      await openTaskComposer({
        title: item.title,
        due_at: item.due_at || item.start_at || "",
        item_id: item.id,
        category: item.category,
      });
    } catch (failure) {
      toast(failure.message);
    }
  }

  async function viewCalendar() {
    const page = document.getElementById("pageView");
    page.innerHTML = '<div class="skeleton" aria-label="Chargement du calendrier"></div>';
    const [events, tasks] = await Promise.all([
      api("/api/events"),
      api("/api/tasks?view=all"),
    ]);
    state.events = events;
    const linkedItems = new Set(tasks.map((task) => task.item_id).filter(Boolean));
    const groups = new Map();
    for (const event of events) {
      const key = formatDay(event.start_at);
      if (!groups.has(key)) groups.set(key, []);
      groups.get(key).push(event);
    }
    const content = [...groups.entries()].map(([day, items]) =>
      `<section><h2 class="calendar-day">${esc(day)}</h2><div class="calendar-list">${items.map((event) => eventRow(event, linkedItems)).join("")}</div></section>`,
    ).join("");
    page.innerHTML = `${pageHeader("Calendrier", "Cours, rendez-vous et échéances. Transforme un événement en tâche quand une action est nécessaire.")}<div>${content || '<section class="panel"><div class="empty-state"><strong>Aucun événement à afficher.</strong><p>Les calendriers Moodle et Outlook apparaissent après leur prochaine synchronisation.</p></div></section>'}</div>`;
  }

  async function openItem(id) {
    try {
      const detail = await api(`/api/items/${id}`);
      const item = detail.item;
      const dialog = document.createElement("dialog");
      dialog.className = "item-dialog";
      dialog.innerHTML = `<div class="dialog-panel">
        <header class="dialog-head"><div><h2>${esc(item.title)}</h2><p>${esc(item.category || "À trier")} · ${esc(item.kind)}${item.author ? ` · ${esc(item.author)}` : ""}</p></div><button class="btn btn-icon btn-quiet" type="button" aria-label="Fermer" onclick="this.closest('dialog').close();this.closest('dialog').remove()">${icons.close}<span>Fermer</span></button></header>
        <div class="dialog-body">
          <div class="prose">${esc(item.body_md || item.summary || "Pas de contenu détaillé.")}</div>
          ${item.url ? `<p><a href="${esc(item.url)}" target="_blank" rel="noreferrer">Ouvrir la source</a></p>` : ""}
          ${detail.documents?.length ? `<h3 class="panel-title">Documents</h3>${detail.documents.map((document) => `<p><a href="/api/documents/${Number(document.id)}/file" target="_blank" rel="noreferrer">${esc(document.title)}</a> · ${Math.round(document.size / 1024)} Ko</p>`).join("")}` : ""}
          ${detail.tasks?.length ? `<p class="panel-description">Une tâche est déjà liée à cet élément.</p>` : `<button class="btn btn-primary" type="button" onclick="HelixUI.createTaskFromItem(${Number(item.id)});this.closest('dialog').close();this.closest('dialog').remove()">${icons.add}<span>Créer une tâche depuis cet élément</span></button>`}
          <button class="btn btn-quiet" type="button" onclick="HelixUI.markRead(${Number(item.id)},this)">Marquer comme lu</button>
          <button class="btn btn-quiet" type="button" onclick="HelixUI.addNote(${Number(item.id)})">Ajouter une note</button>
        </div>
      </div>`;
      document.body.appendChild(dialog);
      dialog.addEventListener("click", (event) => {
        if (event.target === dialog) {
          dialog.close();
          dialog.remove();
        }
      });
      dialog.addEventListener("close", () => dialog.remove(), { once: true });
      dialog.showModal();
    } catch (failure) {
      toast(failure.message);
    }
  }

  async function markRead(id, button) {
    try {
      await api(`/api/items/${id}`, { method: "PATCH", body: JSON.stringify({ status: "read" }) });
      button.textContent = "Lu ✓";
      button.disabled = true;
      toast("Élément marqué comme lu.");
      refresh();
    } catch (failure) {
      toast(failure.message);
    }
  }

  async function addNote(itemId) {
    const content = window.prompt("Note à associer à cet élément :");
    if (!content?.trim()) return;
    try {
      await api("/api/notes", {
        method: "POST",
        body: JSON.stringify({ title: "Note", body_md: content.trim(), item_id: itemId }),
      });
      toast("Note enregistrée.");
    } catch (failure) {
      toast(failure.message);
    }
  }

  async function viewInbox() {
    const page = document.getElementById("pageView");
    page.innerHTML = '<div class="skeleton" aria-label="Chargement de la boîte de réception"></div>';
    const categories = state.categories || await api("/api/categories");
    state.categories = categories;
    page.innerHTML = `${pageHeader("Boîte de réception", "Tout ce qui arrive de tes sources, recherchable et classable.")}
      <section class="panel">
        <div class="search-bar">${icons.search}<label class="visually-hidden" for="inboxSearch">Rechercher</label><input id="inboxSearch" type="search" placeholder="Titre, contenu ou expéditeur…"></div>
        <div class="form-grid" style="margin-bottom:14px">
          <label class="form-field">Catégorie<select id="inboxCategory"><option value="">Toutes les catégories</option>${categories.map((category) => `<option value="${esc(category.name)}">${esc(category.name)}</option>`).join("")}</select></label>
          <label class="form-field">État<select id="inboxStatus"><option value="">Tous</option><option value="new">Non lu</option><option value="read">Lu</option><option value="done">Terminé</option></select></label>
        </div>
        <div id="inboxList" class="activity-list"><div class="empty-state">Recherche en cours…</div></div>
        <button class="btn" id="loadMoreItems" type="button" hidden>Charger plus</button>
      </section>`;
    const search = document.getElementById("inboxSearch");
    const category = document.getElementById("inboxCategory");
    const status = document.getElementById("inboxStatus");
    const list = document.getElementById("inboxList");
    const more = document.getElementById("loadMoreItems");
    let offset = 0;
    let debounceTimer;
    async function load(reset = false) {
      if (reset) offset = 0;
      const params = new URLSearchParams({ limit: "80", offset: String(offset) });
      if (search.value.trim()) params.set("q", search.value.trim());
      if (category.value) params.set("category", category.value);
      if (status.value) params.set("status", status.value);
      try {
        const items = await api(`/api/items?${params}`);
        list.innerHTML = reset ? "" : list.innerHTML;
        const rows = items.map((item) => itemRow(item)).join("");
        if (reset) list.innerHTML = rows || '<div class="empty-state"><strong>Aucun résultat.</strong><p>Essaie un autre mot ou retire un filtre.</p></div>';
        else list.insertAdjacentHTML("beforeend", rows);
        offset += items.length;
        more.hidden = items.length < 80;
      } catch (failure) {
        list.innerHTML = `<div class="error-state"><strong>La boîte n’a pas pu se charger.</strong><p>${esc(failure.message)}</p><button class="btn" type="button" onclick="HelixUI.refresh()">Réessayer</button></div>`;
      }
    }
    search.addEventListener("input", () => {
      clearTimeout(debounceTimer);
      debounceTimer = setTimeout(() => load(true), 220);
    });
    category.addEventListener("change", () => load(true));
    status.addEventListener("change", () => load(true));
    more.addEventListener("click", () => load(false));
    await load(true);
  }

  async function viewDocuments() {
    const page = document.getElementById("pageView");
    page.innerHTML = '<div class="skeleton" aria-label="Chargement des documents"></div>';
    const docs = await api("/api/documents");
    page.innerHTML = `${pageHeader("Documents", "Tes fichiers importés, consultables sans perdre leur format d’origine.")}
      <section class="panel"><label class="search-bar">${icons.search}<span class="visually-hidden">Rechercher des documents</span><input id="documentSearch" type="search" placeholder="Nom de fichier ou type…"></label><div id="documentList" class="activity-list"></div></section>`;
    const render = () => {
      const query = document.getElementById("documentSearch").value.toLocaleLowerCase("fr").trim();
      const found = docs.filter((doc) => `${doc.title} ${doc.mime || ""}`.toLocaleLowerCase("fr").includes(query));
      document.getElementById("documentList").innerHTML = found.map((doc) => `
        <div class="item-row"><div class="item-copy"><a class="item-title" href="/api/documents/${Number(doc.id)}/file" target="_blank" rel="noreferrer">${esc(doc.title)}</a><div class="item-summary">${esc(doc.mime || "Fichier")} · ${Math.max(1, Math.round(doc.size / 1024))} Ko</div></div></div>`).join("") || '<div class="empty-state"><strong>Aucun document trouvé.</strong><p>Les fichiers provenant des dossiers synchronisés apparaissent ici.</p></div>';
    };
    document.getElementById("documentSearch").addEventListener("input", render);
    render();
  }

  async function viewNotes() {
    const page = document.getElementById("pageView");
    page.innerHTML = '<div class="skeleton" aria-label="Chargement des notes"></div>';
    const notes = await api("/api/notes");
    page.innerHTML = `${pageHeader("Notes", "Capture tes idées et garde-les près des cours et documents.")}
      <div class="settings-grid">
        <section class="settings-panel"><h2>Écrire une note</h2><p>Tu peux utiliser le Markdown simple.</p>
          <form id="noteForm"><label class="form-field">Titre<input id="noteTitle" maxlength="160" placeholder="Titre de la note"></label><label class="form-field" style="margin-top:12px">Contenu<textarea id="noteBody" rows="5" placeholder="Écrire une idée, un rappel ou un résumé…"></textarea></label><button class="btn btn-primary" style="margin-top:12px" type="submit">Enregistrer la note</button></form>
        </section>
        <section class="settings-panel"><h2>Notes récentes</h2><div id="noteList" class="activity-list">${notes.map((note) => `<article class="item-row"><div class="item-copy"><div class="item-title">${esc(note.title)}</div><div class="item-summary">${esc(note.body_md).slice(0, 260)}</div><div class="item-meta"><span class="tag">${formatDate(note.updated_at, { hour: undefined, minute: undefined })}</span></div></div></article>`).join("") || '<div class="empty-state"><strong>Pas encore de notes.</strong><p>Crée une note pour garder une décision ou une idée importante.</p></div>'}</div></section>
      </div>`;
    document.getElementById("noteForm").addEventListener("submit", async (event) => {
      event.preventDefault();
      const title = document.getElementById("noteTitle").value.trim() || "Note";
      const body_md = document.getElementById("noteBody").value;
      if (!body_md.trim()) return toast("Écris le contenu de ta note avant de l’enregistrer.");
      try {
        await api("/api/notes", { method: "POST", body: JSON.stringify({ title, body_md }) });
        toast("Note enregistrée.");
        await refresh();
      } catch (failure) {
        toast(failure.message);
      }
    });
  }

  async function viewSettings() {
    const page = document.getElementById("pageView");
    page.innerHTML = '<div class="skeleton" aria-label="Chargement des réglages"></div>';
    const [config, sources, settings, readiness] = await Promise.all([
      api("/api/config"),
      api("/api/sources"),
      api("/api/settings"),
      api("/api/readiness"),
    ]);
    page.innerHTML = `${pageHeader("Réglages", "Connexions, calendrier et fonctionnement du hub.")}
      <div class="settings-grid">
        <section class="settings-panel"><h2>État du hub</h2><p>${readiness.ok} prêt(s) · ${readiness.warnings} à vérifier · ${readiness.missing} manquant(s)</p>
          <div class="activity-list">${readiness.checks.map((check) => `<div class="settings-source"><span class="source-dot ${check.status === "missing" ? "is-error" : ""}"></span><span class="settings-source-copy"><span class="settings-source-name">${esc(check.label)}</span><span class="settings-source-detail">${esc(check.detail)}</span>${check.action ? `<span class="settings-source-detail">${esc(check.action)}</span>` : ""}</span></div>`).join("")}</div>
        </section>
        <section class="settings-panel"><h2>Calendrier et rappels</h2><p>Le flux ICS est en lecture seule. Les notifications locales et ntfy suivent le réglage du serveur.</p><label class="form-field">Lien du calendrier<input id="calendarUrl" readonly value="${esc(config.calendar_url)}"></label><button class="btn" style="margin-top:9px" type="button" onclick="HelixUI.copyCalendarUrl()">Copier le lien ICS</button><div class="settings-source-detail" style="margin-top:10px">Fuseau : ${esc(config.timezone)} · Synchronisation toutes les ${Number(config.sync_interval_hours)} h</div><button class="btn" style="margin-top:13px" type="button" onclick="HelixUI.testNotify(this)">Envoyer une notification test</button></section>
        <section class="settings-panel"><h2>Sources de données</h2><p>Dernier état de chaque connexion et synchronisation manuelle.</p>
          <div class="activity-list">${sources.map((source) => `<div class="settings-source"><span class="source-dot ${source.last_status === "error" ? "is-error" : ""}"></span><span class="settings-source-copy"><span class="settings-source-name">${esc(source.name)}</span><span class="settings-source-detail">${esc(source.kind)} · ${source.last_sync_at ? `synchronisé ${formatDate(source.last_sync_at)}` : "pas encore synchronisé"} · ${source.enabled ? "actif" : "désactivé"}</span>${source.last_error ? `<span class="settings-error">${esc(source.last_error)}</span>` : ""}</span><button class="btn btn-small" type="button" onclick="HelixUI.syncOne(${Number(source.id)},this)">Synchroniser</button></div>`).join("") || '<div class="empty-state"><strong>Aucune source.</strong><p>Ajoute Moodle, Outlook ou un dossier depuis le terminal.</p></div>'}</div>
        </section>
        <section class="settings-panel"><h2>État de la synchronisation</h2><p>Le serveur lance une synchro au démarrage puis selon la fréquence configurée.</p><div class="stats-line"><span><strong>${sources.length}</strong> source(s)</span><span><strong>${sources.filter((source) => source.last_status === "error").length}</strong> erreur(s)</span></div><button class="btn btn-primary" style="margin-top:14px" type="button" onclick="HelixUI.syncAll(this)">${icons.sync}<span>Synchroniser toutes les sources</span></button><details style="margin-top:18px"><summary class="source-status">Détails techniques des réglages</summary><pre class="item-summary">${esc(JSON.stringify(settings, null, 2))}</pre></details></section>
      </div>`;
  }

  function copyCalendarUrl() {
    const input = document.getElementById("calendarUrl");
    if (!input) return;
    input.select();
    navigator.clipboard?.writeText(input.value)
      .then(() => toast("Lien du calendrier copié."))
      .catch(() => toast("Sélectionne le lien puis copie-le."));
  }

  async function syncOne(id, button) {
    const old = button.textContent;
    button.disabled = true;
    button.textContent = "Lancement…";
    try {
      await api(`/api/sources/${id}/sync`, { method: "POST" });
      toast("Synchronisation lancée. Helix actualisera les données dès qu’elle termine.");
      setTimeout(() => refresh(), 1400);
    } catch (failure) {
      toast(failure.message);
    } finally {
      button.disabled = false;
      button.textContent = old;
    }
  }

  async function syncAll(button) {
    const old = button.innerHTML;
    button.disabled = true;
    button.textContent = "Lancement…";
    try {
      const sources = await api("/api/sources");
      const enabled = sources.filter((source) => source.enabled);
      if (!enabled.length) {
        toast("Aucune source active à synchroniser.");
        return;
      }
      await Promise.all(enabled.map((source) =>
        api(`/api/sources/${source.id}/sync`, { method: "POST" }),
      ));
      toast(`Synchronisation lancée pour ${enabled.length} source${enabled.length === 1 ? "" : "s"}.`);
      setTimeout(() => refresh(), 1500);
    } catch (failure) {
      toast(`La synchronisation n’a pas pu démarrer : ${failure.message}`);
    } finally {
      button.disabled = false;
      button.innerHTML = old;
    }
  }

  async function testNotify(button) {
    const old = button.textContent;
    button.disabled = true;
    button.textContent = "Envoi…";
    try {
      await api("/api/notifications/test", { method: "POST" });
      toast("Notification test envoyée.");
    } catch (failure) {
      toast(failure.message);
    } finally {
      button.disabled = false;
      button.textContent = old;
    }
  }

  async function openMoreMenu() {
    const dialog = document.getElementById("moreDialog");
    dialog.innerHTML = `<header class="dialog-head"><div><h2>Autres espaces</h2><p>Documents, notes et réglages.</p></div><button class="btn btn-icon btn-quiet" type="button" aria-label="Fermer" onclick="document.getElementById('moreDialog').close()">${icons.close}<span>Fermer</span></button></header>
      ${navButton("documents", "Documents", "documents")}
      ${navButton("notes", "Notes", "notes")}
      ${navButton("settings", "Réglages", "settings")}
      <button class="logout-button" type="button" onclick="HelixUI.logout()">Se déconnecter</button>`;
    dialog.querySelectorAll("[data-view]").forEach((button) => {
      button.addEventListener("click", () => {
        dialog.close();
        navigate(button.dataset.view);
      });
    });
    dialog.showModal();
  }

  async function logout() {
    try {
      await api("/api/logout", { method: "POST" });
    } finally {
      state.user = null;
      state.reviewSeen.clear();
      showLogin();
    }
  }

  function renderError(failure) {
    const page = document.getElementById("pageView");
    if (!page) return toast(failure.message);
    if (failure.offline) {
      page.innerHTML = `<section class="offline-inline">
        <div class="offline-mark" aria-hidden="true">${icons.helix}</div>
        <h1>Connexion interrompue</h1>
        <p>Le serveur Helix n’est plus joignable. Tes données restent sur l’hôte et ne sont pas remplacées par des copies périmées.</p>
        <p class="offline-note">Vérifie Tailscale sur ton téléphone et que le serveur est allumé.</p>
        <button class="btn btn-primary" type="button" onclick="HelixUI.retryConnection(this)">Réessayer</button>
      </section>`;
      return;
    }
    page.innerHTML = `<div class="error-state"><strong>Cette page n’a pas pu se charger.</strong><p>${esc(failure.message)}</p><button class="btn" type="button" onclick="HelixUI.refresh()">Réessayer</button></div>`;
  }

  async function boot() {
    try {
      state.user = await api("/api/me");
      await showApp();
    } catch (failure) {
      if (failure.unauthorized) showLogin();
      else showOffline(failure.message);
    }
  }

  window.HelixUI = {
    addNote,
    checkOverdueTasks,
    copyCalendarUrl,
    createTaskFromEvent,
    createTaskFromItem,
    deferOverdueReview,
    logout,
    markRead,
    navigate,
    openItem,
    openTaskComposer,
    refresh,
    retryConnection,
    saveReschedule,
    setTaskFilter,
    syncAll,
    syncOne,
    taskAction,
    testNotify,
    toggleReschedule,
  };

  const localDevelopmentHost = location.hostname === "localhost"
    || location.hostname.endsWith(".localhost")
    || location.hostname === "127.0.0.1";
  if ("serviceWorker" in navigator && (location.protocol === "https:" || localDevelopmentHost)) {
    const hadController = Boolean(navigator.serviceWorker.controller);
    if (hadController) {
      navigator.serviceWorker.addEventListener("controllerchange", () => {
        const refreshKey = `helix-sw-reloaded:${PWA_CACHE_VERSION}`;
        if (sessionStorage.getItem(refreshKey) === "1") return;
        sessionStorage.setItem(refreshKey, "1");
        location.reload();
      }, { once: true });
    }
    navigator.serviceWorker.register("/sw.js", { updateViaCache: "none" })
      .then((registration) => registration.update())
      .catch(() => {});
  }

  boot();
})();
