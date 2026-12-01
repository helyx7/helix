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
    documents: [],
    documentKind: "all",
    taskFilter: "active",
    taskQuery: "",
    reviewSeen: new Set(),
    focusTask: null,
    quietRefresh: false,
    pendingAction: null,
    refreshSeq: 0,
    refreshPending: false,
    taskIndex: new Map(), // tasks as last rendered, read by the edit form
    ptrBusy: false,
  };
  const UNDO_DELAY = 5000;
  const LIVE_VIEWS = ["today", "tasks", "calendar", "settings"];
  const VIEWS = ["today", "tasks", "calendar", "inbox", "documents", "notes", "settings"];
  const PWA_CACHE_VERSION = "helix-shell-v17";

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
    bell: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M6.5 16.5V11a5.5 5.5 0 0 1 11 0v5.5l1.5 1.8H5z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/><path d="M10 20.5a2.2 2.2 0 0 0 4 0" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>',
    bellOff: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M8 7.2A5.5 5.5 0 0 1 17.5 11v4.2M17 18.3H5l1.5-1.8V11c0-.6.1-1.2.3-1.8" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/><path d="M10 20.5a2.2 2.2 0 0 0 4 0M4 4l16 16" stroke="currentColor" stroke-width="1.7" stroke-linecap="round"/></svg>',
    clock: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><circle cx="12" cy="12" r="8.2" stroke="currentColor" stroke-width="1.7"/><path d="M12 7.5V12l3 2" stroke="currentColor" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/></svg>',
    alert: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M12 4 21 19.5H3z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/><path d="M12 10v4.2" stroke="currentColor" stroke-width="1.8" stroke-linecap="round"/><circle cx="12" cy="17" r="1" fill="currentColor"/></svg>',
    moon: '<svg viewBox="0 0 24 24" fill="none" aria-hidden="true"><path d="M19.5 14.6A7.8 7.8 0 0 1 9.4 4.5a7.8 7.8 0 1 0 10.1 10.1Z" stroke="currentColor" stroke-width="1.7" stroke-linejoin="round"/></svg>',
  };

  const esc = (value) =>
    String(value ?? "").replace(/[&<>"']/g, (character) => ({
      "&": "&amp;",
      "<": "&lt;",
      ">": "&gt;",
      '"': "&quot;",
      "'": "&#39;",
    })[character]);

  // Like api(), but a missing endpoint (older server) returns null instead of failing the page.
  // Only a 404 is swallowed; any other error is rethrown so the page shows its error state.
  async function optionalApi(path) {
    try {
      return await api(path);
    } catch (failure) {
      if (failure.status === 404) return null;
      throw failure;
    }
  }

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
      const failure = new Error(
        typeof payload === "object" && payload?.error
          ? payload.error
          : `La demande a échoué (${response.status}). Réessaie.`,
      );
      failure.status = response.status;
      throw failure;
    }
    return payload;
  }

  function toast(message, action = null) {
    const node = document.getElementById("helixToast");
    if (!node) return;
    node.textContent = "";
    const text = document.createElement("span");
    text.textContent = message;
    node.append(text);
    node.classList.toggle("has-action", Boolean(action));
    if (action) {
      const button = document.createElement("button");
      button.type = "button";
      button.className = "toast-action";
      button.textContent = action.label;
      button.addEventListener("click", () => {
        node.classList.remove("is-visible");
        action.run();
      }, { once: true });
      node.append(button);
    }
    node.classList.add("is-visible");
    clearTimeout(state.toastTimer);
    state.toastTimer = setTimeout(() => node.classList.remove("is-visible"), action ? UNDO_DELAY : 3400);
  }

  // French plural: plural(1, "élément") -> "1 élément", plural(3, "élément") -> "3 éléments".
  function plural(count, singular, pluralForm = `${singular}s`) {
    const n = Number(count) || 0;
    return `${n} ${n <= 1 ? singular : pluralForm}`;
  }

  // Skeleton only when a view opens; background refreshes re-render in place.
  function showSkeleton(page, label) {
    if (state.quietRefresh) return;
    page.innerHTML = `<div class="skeleton" aria-label="${label}"></div>`;
  }

  // True while the user is in the middle of something a re-render would destroy.
  function userIsEditing() {
    const view = document.getElementById("pageView");
    if (!view) return false;
    const active = document.activeElement;
    // A field hidden with its form keeps focus for a moment: only a visible field counts.
    if (active && view.contains(active) && active.matches("input, textarea, select") && active.getClientRects().length) return true;
    if (view.querySelector(".reschedule-form:not([hidden]), form[data-dirty]")) return true;
    return Boolean(document.querySelector("dialog[open]:not(#overdueDialog)"));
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
              <li>Ouvre <b>Tailscale</b> sur ton téléphone et vérifie « Connected ».</li>
              <li>Vérifie que l’ordinateur ou le Raspberry Pi qui héberge Helix est allumé.</li>
              <li>Réessaie. Ensuite, l’écran Helix reviendra.</li>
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
        <div class="ptr" id="ptr" aria-hidden="true">${icons.sync}</div>
        <div class="toast" id="helixToast" role="status" aria-live="polite"></div>
      </div>`;

    root.querySelectorAll("[data-view]").forEach((button) => {
      button.addEventListener("click", () => navigate(button.dataset.view));
    });
    root.querySelector("[data-more]").addEventListener("click", openMoreMenu);
    setupPullToRefresh(root.querySelector(".app-main"));
    document.getElementById("overdueDialog").addEventListener("cancel", (event) => {
      event.preventDefault();
      deferOverdueReview();
    });
    document.getElementById("taskComposer").addEventListener("cancel", () => {});
    if (!state.networkListeners) {
      document.addEventListener("focusout", flushPendingRefresh);
      document.addEventListener("close", flushPendingRefresh, true); // <dialog> close does not bubble
      // Never lose a decision that is still inside its "Annuler" window.
      window.addEventListener("pagehide", () => commitPendingAction({ keepalive: true }));
      document.addEventListener("visibilitychange", () => {
        if (document.visibilityState === "hidden") commitPendingAction({ keepalive: true });
      });
      window.addEventListener("offline", () => setServerOnline(false));
      window.addEventListener("online", () => retryConnection());
      state.networkListeners = true;
    }

    navigate(state.view || "today");
    checkUnsentAction();
    if (state.timer) clearInterval(state.timer);
    state.timer = setInterval(() => {
      if (document.visibilityState === "visible") {
        if (state.serverOnline) {
          refresh({ quiet: true });
          checkOverdueTasks();
        } else {
          retryConnection();
        }
      }
    }, 60000);
    if (state.stream) state.stream.close();
    state.stream = new EventSource("/api/stream");
    state.stream.addEventListener("error", () => setServerOnline(false));
    state.stream.addEventListener("refresh", () => {
      refresh({ quiet: true });
      checkOverdueTasks();
    });
    checkOverdueTasks();
  }

  // Pull down at the top of the page: sync, then refresh. Passive listeners, so normal scrolling is never blocked.
  function setupPullToRefresh(main) {
    const indicator = document.getElementById("ptr");
    const threshold = 48; // px of indicator travel; the finger moves twice as far
    let startX = null;
    let startY = null;
    let distance = 0;
    const show = (px) => {
      indicator.style.setProperty("--pull", `${px}px`);
      indicator.style.setProperty("--ratio", String(Math.min(1, px / threshold)));
    };
    // A scrollable element under the finger (textarea, code block, list) keeps its own gesture.
    const insideInnerScroller = (target) => {
      for (let el = target; el && el !== main; el = el.parentElement) {
        if (el.scrollHeight > el.clientHeight + 1 && /(auto|scroll)/.test(getComputedStyle(el).overflowY)) return true;
      }
      return false;
    };
    main.addEventListener("touchstart", (event) => {
      const blocked = state.ptrBusy || event.touches.length !== 1 || main.scrollTop > 0
        || document.querySelector("dialog[open]") || document.activeElement?.matches?.("input, textarea, select")
        || insideInnerScroller(event.target);
      startX = blocked ? null : event.touches[0].clientX;
      startY = blocked ? null : event.touches[0].clientY;
      distance = 0;
    }, { passive: true });
    main.addEventListener("touchmove", (event) => {
      if (startY === null) return;
      const dx = event.touches[0].clientX - startX;
      const dy = event.touches[0].clientY - startY;
      // Abandon on a sideways or upward gesture, or once the page has scrolled.
      if (main.scrollTop > 0 || dy <= 0 || Math.abs(dx) > dy) {
        startY = null;
        show(0);
        return;
      }
      distance = Math.min(dy / 2, threshold * 2);
      show(distance);
    }, { passive: true });
    const end = () => {
      const ready = startY !== null && distance >= threshold;
      startY = null;
      if (ready) pullToRefresh(indicator);
      else show(0);
    };
    main.addEventListener("touchend", end, { passive: true });
    // The browser cancels a touch when it takes the gesture over: that is never a pull, so only reset.
    main.addEventListener("touchcancel", () => {
      startY = null;
      show(0);
    }, { passive: true });
  }

  async function pullToRefresh(indicator) {
    state.ptrBusy = true;
    indicator.classList.add("is-loading");
    indicator.style.setProperty("--pull", "48px"); // parks the indicator where a completed pull left it
    indicator.style.setProperty("--ratio", "1");
    try {
      if (!state.serverOnline) throw new Error("Serveur inaccessible : impossible d’actualiser pour le moment.");
      try {
        await api("/api/sync", { method: "POST" });
      } catch (failure) {
        if (failure.status !== 409) throw failure; // 409 : une synchro tourne déjà, on affiche ce qui est là
      }
      await refresh();
    } catch (failure) {
      toast(failure.message);
    } finally {
      state.ptrBusy = false;
      indicator.classList.remove("is-loading");
      indicator.style.setProperty("--pull", "0px");
      indicator.style.setProperty("--ratio", "0");
    }
  }

  function navigate(view) {
    if (view === "more") return openMoreMenu();
    commitPendingAction();
    state.view = view;
    root.querySelectorAll("[data-view]").forEach((button) => {
      const active = button.dataset.view === view;
      button.setAttribute("aria-current", active ? "page" : "false");
    });
    // The phone tab bar has no tab for these views: mark "Plus" as the current place.
    root.querySelector("[data-more]")?.setAttribute("aria-current", ["documents", "notes", "settings"].includes(view) ? "page" : "false");
    const main = root.querySelector(".app-main");
    if (main) main.scrollTop = 0;
    refresh();
  }

  // quiet: background refresh (timer, SSE, after an action). No skeleton, scroll kept,
  // and skipped entirely while the user is typing or has a form open.
  async function refresh({ quiet = false } = {}) {
    if (quiet && !LIVE_VIEWS.includes(state.view)) return;
    if (quiet && userIsEditing()) {
      state.refreshPending = true; // run once the user is done (see flushPendingRefresh)
      return;
    }
    state.refreshPending = false;
    const seq = ++state.refreshSeq;
    const main = root.querySelector(".app-main");
    const scrollTop = main ? main.scrollTop : 0;
    // The render replaces every row: remember which descriptions the user opened, and reopen them.
    const openDescriptions = quiet
      ? new Set([...root.querySelectorAll("details.desc[open][data-desc-key]")].map((el) => el.dataset.descKey))
      : null;
    state.quietRefresh = quiet;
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
      await (loaders[state.view] || viewToday)(seq);
      if (seq !== state.refreshSeq) return;
      hidePendingRows();
      if (openDescriptions?.size) {
        root.querySelectorAll("details.desc[data-desc-key]").forEach((el) => { el.open = openDescriptions.has(el.dataset.descKey); });
      }
      if (quiet && main) main.scrollTop = scrollTop;
    } catch (failure) {
      if (seq !== state.refreshSeq) return;
      // A failed background update keeps what is on screen; only a view the user opened shows the error page.
      if (quiet) {
        if (!failure.offline && !failure.unauthorized) toast(`Mise à jour impossible : ${failure.message}`);
      } else {
        renderError(failure);
      }
    } finally {
      if (seq === state.refreshSeq) state.quietRefresh = false;
    }
  }

  // Runs a background refresh that was skipped while the user was editing.
  function flushPendingRefresh() {
    setTimeout(() => {
      if (state.refreshPending && !userIsEditing()) refresh({ quiet: true });
    }, 0);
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

  // "dimanche 29 novembre" -> "Dimanche 29 novembre" (French keeps month names lowercase).
  function capitalize(text) {
    const value = String(text || "");
    return value.charAt(0).toLocaleUpperCase("fr") + value.slice(1);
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

  // Description of a task or event. Blank runs are collapsed; long text is clamped to 2 lines behind a native
  // <details> until expanded. With no text, a quiet one-line fallback built from fields the row already has.
  // key ("task-3", "event-7") lets an opened description stay open across live refreshes.
  function descriptionBlock(text, fallback = "", key = "") {
    const value = String(text ?? "").replace(/[ \t]+\n/g, "\n").replace(/\n{3,}/g, "\n\n").trim();
    if (!value) return fallback ? `<p class="desc is-fallback">${esc(fallback)}</p>` : "";
    if (value.length <= 140 && !value.includes("\n")) return `<p class="desc">${esc(value)}</p>`;
    const preview = value.replace(/\s+/g, " ");
    return `<details class="desc" data-desc-key="${esc(key)}"><summary><span class="desc-preview">${esc(preview)}</span><span class="desc-toggle is-more">Lire la suite</span><span class="desc-toggle is-less">Réduire</span></summary><p>${esc(value)}</p></details>`;
  }

  // Fallback for a task: only the category and due date the row already shows.
  function taskFallback(task) {
    const category = task.category ? `Catégorie ${task.category}` : "Sans catégorie";
    return `${category} · ${task.due_at ? `échéance le ${formatDate(task.due_at)}` : "sans échéance"}`;
  }

  // Fallback for an event: built from its own fields only (time, location, module, linked note).
  function eventFallback(event, time) {
    const parts = [event.all_day ? "Journée entière" : `Dès ${time}`];
    if (event.location) parts.push(`à ${event.location}`);
    if (event.module) parts.push(`module ${event.module}`);
    if (event.note_title) parts.push(`note liée : ${event.note_title}`);
    return parts.join(" · ");
  }

  function taskRow(task, context = "list") {
    const id = Number(task.id);
    // "dialog" rows live in the overdue dialog while the same task is also on Today:
    // each context needs its own element ids.
    const review = context === "review" || context === "dialog";
    const prefix = context === "dialog" ? "dialog" : review ? "review" : "list";
    const active = task.status === "open" || task.status === "late";
    state.taskIndex.set(id, task);
    const due = task.due_at
      ? `<time datetime="${esc(task.due_at)}">${formatDate(task.due_at)}</time>`
      : '<span>Sans échéance</span>';
    const actions = active ? `
      <div class="task-actions">
        <button class="btn btn-small ${context === "dialog" ? "btn-primary" : "btn-complete"}" type="button" onclick="HelixUI.taskAction(${id},'complete',this,'${prefix}')">${icons.check}<span>Terminée</span></button>
        ${review ? `<button class="btn btn-small" type="button" onclick="HelixUI.taskAction(${id},'keep_overdue',this,'${prefix}')">Garder en retard</button>` : ""}
        <button class="btn btn-small" type="button" onclick="HelixUI.toggleReschedule(${id},'${prefix}')">Reporter</button>
        <button class="btn btn-small btn-quiet" type="button" onclick="HelixUI.openTaskEditor(${id})">Modifier</button>
        <button class="btn btn-small btn-quiet task-dismiss" type="button" onclick="HelixUI.taskAction(${id},'dismiss',this,'${prefix}')" title="Retirer de Helix, sans supprimer l’élément source">Retirer de Helix</button>
      </div>
      <div class="reschedule-form" id="reschedule-${prefix}-${id}" hidden>
        <label>Nouvelle échéance
        <input id="reschedule-date-${prefix}-${id}" type="datetime-local" value="${rescheduleDateValue(task.due_at)}">
        </label>
        <button class="btn btn-primary btn-small" type="button" onclick="HelixUI.saveReschedule(${id},'${prefix}',this)">Enregistrer</button>
      </div>` : "";
    return `<article class="task-row ${isOverdue(task) ? "is-overdue" : ""} ${review ? "review-row" : ""}" data-task-id="${id}">
      ${active
        ? `<button class="task-mark" type="button" aria-label="Marquer « ${esc(task.title)} » comme terminée" onclick="HelixUI.taskAction(${id},'complete',this,'${prefix}')">${icons.check}</button>`
        : `<span class="task-mark" aria-hidden="true">${icons.check}</span>`}
      <div class="task-copy">
        <div class="task-title">${esc(task.title)}</div>
        ${descriptionBlock(task.description, taskFallback(task), `task-${id}`)}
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
        ${descriptionBlock(event.description, eventFallback(event, time), `event-${Number(event.id)}`)}
        <div class="event-meta">${event.location ? `${esc(event.location)} · ` : ""}${esc(event.category || "Calendrier")}${event.module ? ` · Module ${esc(event.module)}` : ""}</div>
        ${event.note_excerpt ? `<div class="event-note"><span class="event-note-label">${esc(event.note_title || "Note liée")}</span><span>${esc(event.note_excerpt)}</span></div>` : ""}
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

  async function viewToday(seq = state.refreshSeq) {
    const page = document.getElementById("pageView");
    showSkeleton(page, "Chargement de la vue du jour");
    const [dashboard, tasks, events, sources, notices, notifyStatus] = await Promise.all([
      api("/api/dashboard"),
      api("/api/tasks?view=active"),
      api("/api/events"),
      api("/api/sources"),
      optionalApi("/api/notifications?limit=20"),
      loadNotifyStatus(),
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

    if (seq !== state.refreshSeq) return; // a newer refresh owns the page
    page.innerHTML = `
      <header class="today-intro">
        <div class="today-intro-copy">
          <h1>Bonjour, ${esc(state.user?.username || "toi")}.</h1>
          <p><span class="today-date">${capitalize(formatDay(now))}</span> · Voici ce qui mérite ton attention.</p>
        </div>
        <div class="page-actions">
          <button class="btn btn-primary new-task-action" type="button" onclick="HelixUI.openTaskComposer()">${icons.add}<span>Nouvelle tâche</span></button>
          <button class="btn" type="button" onclick="HelixUI.syncAll(this)">${icons.sync}<span>Synchroniser</span></button>
        </div>
      </header>
      <nav class="overview-strip" aria-label="Résumé du jour">
        <button class="overview-cell ${needsDecision.length ? "is-danger" : ""}" type="button" onclick="HelixUI.openTasks('review')">
          <span class="overview-label"><strong>À décider</strong><span>Échéances dépassées</span></span>
          <span class="overview-value">${needsDecision.length}</span>
        </button>
        <button class="overview-cell ${dueToday.length ? "is-alert" : ""}" type="button" onclick="HelixUI.openTasks('active')">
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
            <div class="list">${dueWeek.map((task) => `<div class="week-row" data-task-id="${Number(task.id)}"><time class="week-date" datetime="${esc(task.due_at)}">${formatDate(task.due_at, { weekday: "short", day: "numeric", month: "short" })}</time><div class="week-copy"><strong>${esc(task.title)}</strong><span>${esc(task.category || "Sans catégorie")}</span></div>${taskRowAction(task)}</div>`).join("") || '<div class="empty-state"><strong>Aucune échéance cette semaine.</strong><p>Tu peux planifier une tâche sans date et la compléter plus tard.</p></div>'}</div>
          </section>
        </div>

        <aside class="today-secondary">
          <section class="panel" aria-labelledby="sourceHealthHeading">
            <header class="panel-header">
              <div><h2 class="panel-title" id="sourceHealthHeading">Synchronisation</h2><p class="panel-description">${latestSync ? `Dernière mise à jour · ${formatDate(latestSync)}` : "Pas encore de synchronisation"}</p></div>
              <span class="status-pill ${sourceErrors.length ? "is-error" : "is-good"}"><span class="source-dot ${sourceErrors.length ? "is-error" : ""}" aria-hidden="true"></span>${sourceErrors.length ? "À vérifier" : "À jour"}</span>
            </header>
            ${sources.length ? `<div class="source-row"><div class="source-copy"><div class="source-name">${esc(sourceSummary)}</div><div class="source-status">${sourceErrors.length ? "Ouvre Réglages pour voir les erreurs." : "Prochaine mise à jour automatique selon le planning."}</div></div><button class="btn btn-small" type="button" onclick="HelixUI.navigate('settings')">Détails</button></div>` : sourcesEmptyState()}
            ${sourceErrors.slice(0, 2).map((source) => `<div class="source-row"><span class="source-copy"><span class="source-name">${esc(source.name)}</span><span class="source-status is-error">${esc(source.last_error || "Échec de synchronisation")}</span></span></div>`).join("")}
          </section>

          ${notificationsPanel(notices || [], notifyStatus, { limit: 4, compact: true, exclude: new Set(needsDecision.map((task) => Number(task.id))) })}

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
            <header class="panel-header"><div><h2 class="panel-title" id="recentHeading">Récemment reçu</h2><p class="panel-description">${plural(dashboard.totals.items, "élément")} dans ton hub.</p></div><button class="btn btn-small btn-quiet" type="button" onclick="HelixUI.navigate('inbox')">Tout voir</button></header>
            <div class="activity-list">${recent.map((item) => itemRow(item, true)).join("") || '<p class="activity-empty">Aucun élément pour le moment.</p>'}</div>
            <div class="stats-line"><span><strong>${Number(dashboard.totals.documents) || 0}</strong> ${Number(dashboard.totals.documents) > 1 ? "documents" : "document"}</span><span><strong>${Number(dashboard.totals.unread) || 0}</strong> ${Number(dashboard.totals.unread) > 1 ? "non lus" : "non lu"}</span></div>
          </section>
        </aside>
      </div>`;
    focusTaskRow();
  }

  function taskRowAction(task) {
    return `<button class="btn btn-small btn-quiet" type="button" aria-label="Voir « ${esc(task.title)} » dans Tâches" onclick="HelixUI.openTasks('active')">Voir</button>`;
  }

  function openTasks(filter) {
    state.taskFilter = filter;
    state.taskQuery = "";
    navigate("tasks");
  }

  async function viewTasks(seq = state.refreshSeq) {
    const page = document.getElementById("pageView");
    showSkeleton(page, "Chargement des tâches");
    const [tasks, categories] = await Promise.all([
      api("/api/tasks?view=all"),
      state.categories ? Promise.resolve(state.categories) : api("/api/categories"),
    ]);
    state.categories = categories;
    state.allTasks = tasks;
    const actions = `<button class="btn btn-primary new-task-action" type="button" onclick="HelixUI.openTaskComposer()">${icons.add}<span>Nouvelle tâche</span></button>`;
    if (seq !== state.refreshSeq) return; // a newer refresh owns the page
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
      <div class="dialog-body list">${tasks.map((task) => taskRow(task, "dialog")).join("")}</div>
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

  const TASK_MESSAGES = {
    complete: "Tâche terminée.",
    keep_overdue: "Tâche gardée dans « En retard ».",
    reschedule: "Nouvelle échéance enregistrée.",
    dismiss: "Tâche retirée de Helix. La source n’a pas été modifiée.",
  };
  const UNDOABLE = ["complete", "keep_overdue", "dismiss"];

  function hidePendingRows() {
    const pending = state.pendingAction;
    document.querySelectorAll("#pageView [data-task-id]").forEach((row) => {
      row.hidden = Boolean(pending && Number(row.dataset.taskId) === pending.id);
    });
  }

  // Sends a delayed action now (navigation, a second action, the app going to background).
  function commitPendingAction({ keepalive = false } = {}) {
    const pending = state.pendingAction;
    if (!pending) return null;
    clearTimeout(pending.timer);
    state.pendingAction = null;
    const body = JSON.stringify({ action: pending.action });
    if (keepalive) {
      // The page may die before the reply: remember the action, clear it on success,
      // and check it against the server on the next start (checkUnsentAction).
      storeUnsentAction(pending);
      fetch(`/api/tasks/${pending.id}/action`, { method: "POST", credentials: "same-origin", keepalive: true, headers: { "Content-Type": "application/json" }, body })
        .then((response) => { if (response.ok) storeUnsentAction(null); })
        .catch(() => {});
      return null;
    }
    return api(`/api/tasks/${pending.id}/action`, { method: "POST", body })
      .then(() => refresh({ quiet: true }))
      .catch((failure) => {
        hidePendingRows();
        toast(`L’action n’a pas pu être enregistrée : ${failure.message}`);
      });
  }

  const UNSENT_KEY = "helix-unsent-action";
  const ACTION_RESULT = { complete: "done", keep_overdue: "late", dismiss: "dismissed" };

  function storeUnsentAction(pending) {
    try {
      if (pending) localStorage.setItem(UNSENT_KEY, JSON.stringify({ id: pending.id, action: pending.action }));
      else localStorage.removeItem(UNSENT_KEY);
    } catch { /* storage unavailable: nothing to remember */ }
  }

  // After boot: if a decision sent while the app was closing never reached the server, say so.
  async function checkUnsentAction() {
    let unsent = null;
    try { unsent = JSON.parse(localStorage.getItem(UNSENT_KEY) || "null"); } catch { return; }
    if (!unsent) return;
    try {
      const tasks = await api("/api/tasks?view=all");
      const task = tasks.find((item) => Number(item.id) === Number(unsent.id));
      storeUnsentAction(null);
      if (task && task.status !== ACTION_RESULT[unsent.action]) {
        toast(`Une action sur « ${task.title} » n’a pas été enregistrée à la fermeture. Refais-la si besoin.`);
      }
    } catch { /* offline: keep the flag for the next start */ }
  }

  // Today and Tâches: hide the row, wait UNDO_DELAY, then send. "Annuler" in the toast cancels.
  function deferTaskAction(id, action) {
    commitPendingAction();
    state.pendingAction = { id, action, timer: setTimeout(() => commitPendingAction(), UNDO_DELAY) };
    hidePendingRows();
    toast(TASK_MESSAGES[action], {
      label: "Annuler",
      run: () => {
        if (state.pendingAction?.id !== id) {
          toast("Trop tard : l’action est déjà envoyée.");
          return;
        }
        clearTimeout(state.pendingAction.timer);
        state.pendingAction = null;
        hidePendingRows();
        toast("Action annulée. Rien n’a changé.");
      },
    });
  }

  async function taskAction(id, action, button, context = "list") {
    if (context !== "dialog" && UNDOABLE.includes(action)) {
      deferTaskAction(Number(id), action);
      return;
    }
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
      if (context === "dialog" && document.getElementById("overdueDialog")?.open) {
        await refresh({ quiet: true });
        await updateOverdueDialog();
      } else {
        await refresh({ quiet: true });
      }
      toast(TASK_MESSAGES[action] || "Tâche mise à jour.");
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
    else flushPendingRefresh();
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
      // Edit mode (seed.task): the form remembers what it showed, so save sends only what changed.
      const task = seed.task || null;
      const initial = task ? {
        title: String(task.title || "").trim(),
        description: String(task.description || "").trim(),
        due_at: localDateTimeValue(task.due_at),
        priority: String(task.priority ?? 0),
      } : null;
      const priorities = [["0", "Normale"], ["1", "Basse"], ["2", "Importante"], ["3", "Très importante"]];
      if (initial && !priorities.some(([value]) => value === initial.priority)) priorities.push([initial.priority, `Priorité ${initial.priority}`]);
      const priorityValue = task ? initial.priority : "0";
      const heading = task ? "Modifier la tâche" : seed.item_id ? "Créer une tâche depuis cet élément" : "Nouvelle tâche";
      dialog.innerHTML = `<form class="task-form" id="taskForm">
        <header class="task-form-head"><div><h2 id="taskComposerTitle">${heading}</h2><p>${task ? "Change seulement ce qui doit l’être." : "Ajoute une action, avec ou sans échéance."}</p></div><button class="btn btn-icon btn-quiet" type="button" aria-label="Fermer" onclick="document.getElementById('taskComposer').close()">${icons.close}<span>Fermer</span></button></header>
        <label class="form-field">Tâche
          <input name="title" maxlength="240" required autofocus value="${esc(task ? task.title : seed.title || "")}" placeholder="Ex. terminer le dossier de formation">
        </label>
        <label class="form-field">Description (facultative)
          <textarea name="description" maxlength="4000" rows="3" placeholder="Détails, consignes, lieu…">${esc(task ? task.description || "" : "")}</textarea>
        </label>
        <div class="form-grid">
          <label class="form-field">Échéance (facultative)
            <input name="due_at" type="datetime-local" value="${localDateTimeValue(task ? task.due_at : seed.due_at)}">
          </label>
          ${task ? "" : `<label class="form-field">Catégorie
            <select name="category"><option value="">Sans catégorie</option>${categoryOptions}</select>
          </label>`}
        </div>
        <label class="form-field">Priorité
          <select name="priority">${priorities.map(([value, label]) => `<option value="${esc(value)}" ${value === priorityValue ? "selected" : ""}>${esc(label)}</option>`).join("")}</select>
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
        const title = String(values.get("title") || "").trim();
        const description = String(values.get("description") || "").trim();
        const dueValue = values.get("due_at") || "";
        const priority = String(values.get("priority") || "0");
        if (!title) return toast("Donne un titre à la tâche.");
        let url = "/api/tasks";
        let method = "POST";
        let body;
        if (task) {
          // Only changed fields go out: an untouched description or date is not turned into a user edit.
          body = {};
          if (title !== initial.title) body.title = title;
          if (description !== initial.description) body.description = description || null;
          if (dueValue !== initial.due_at) body.due_at = dueValue ? dateValueToIso(dueValue) : null;
          if (priority !== initial.priority) body.priority = Number(priority);
          url = `/api/tasks/${Number(task.id)}`;
          method = "PATCH";
          if (!Object.keys(body).length) {
            dialog.close();
            return toast("Aucune modification à enregistrer.");
          }
        } else {
          body = {
            title,
            description: description || null,
            due_at: dueValue ? dateValueToIso(dueValue) : null,
            category: values.get("category") || null,
            priority: Number(priority),
            ...(values.get("item_id") ? { item_id: Number(values.get("item_id")) } : {}),
          };
        }
        submit.disabled = true;
        submit.textContent = "Enregistrement…";
        try {
          await api(url, { method, body: JSON.stringify(body) });
          dialog.close();
          await refresh({ quiet: true });
          toast(task ? "Tâche modifiée." : "Tâche ajoutée.");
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

  function openTaskEditor(id) {
    const task = state.taskIndex.get(Number(id));
    if (!task) return toast("Tâche introuvable. Actualise la page.");
    openTaskComposer({ task });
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

  async function viewCalendar(seq = state.refreshSeq) {
    const page = document.getElementById("pageView");
    showSkeleton(page, "Chargement du calendrier");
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
    if (seq !== state.refreshSeq) return; // a newer refresh owns the page
    page.innerHTML = `${pageHeader("Calendrier", "Cours, rendez-vous et échéances. Transforme un événement en tâche quand une action est nécessaire.")}<div class="calendar-groups">${content || '<section class="panel"><div class="empty-state"><strong>Aucun événement à afficher.</strong><p>Les calendriers Moodle et Outlook apparaissent après leur prochaine synchronisation.</p></div></section>'}</div>`;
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
      button.innerHTML = `${icons.check}<span>Lu</span>`;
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

  async function viewInbox(seq = state.refreshSeq) {
    const page = document.getElementById("pageView");
    showSkeleton(page, "Chargement de la boîte de réception");
    const categories = state.categories || await api("/api/categories");
    state.categories = categories;
    if (seq !== state.refreshSeq) return; // a newer refresh owns the page
    page.innerHTML = `${pageHeader("Boîte de réception", "Tout ce qui arrive de tes sources, recherchable et classable.")}
      <section class="panel">
        <div class="search-bar">${icons.search}<label class="visually-hidden" for="inboxSearch">Rechercher</label><input id="inboxSearch" type="search" placeholder="Titre, contenu ou expéditeur…"></div>
        <div class="form-grid form-grid-spaced">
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

  const DOCUMENT_KINDS = {
    pdf: { label: "PDF", className: "is-pdf" },
    markdown: { label: "Markdown", className: "is-markdown" },
    image: { label: "Image", className: "is-image" },
    word: { label: "Word", className: "is-word" },
    other: { label: "Fichier", className: "is-other" },
  };

  function documentKind(doc) {
    const mime = String(doc.mime || "").toLowerCase();
    const name = String(doc.title || "").toLowerCase();
    if (mime.includes("pdf") || name.endsWith(".pdf")) return "pdf";
    if (mime.includes("markdown") || name.endsWith(".md")) return "markdown";
    if (mime.startsWith("image/") || /\.(png|jpe?g|gif|webp|svg)$/.test(name)) return "image";
    if (mime.includes("word") || name.endsWith(".docx")) return "word";
    return "other";
  }

  function formatBytes(size) {
    const value = Number(size) || 0;
    if (value < 1024) return `${value} o`;
    if (value < 1024 * 1024) return `${Math.round(value / 1024)} Ko`;
    return `${(value / (1024 * 1024)).toFixed(1).replace(".", ",")} Mo`;
  }

  function documentCard(doc) {
    const kind = documentKind(doc);
    const meta = DOCUMENT_KINDS[kind];
    const description = doc.description
      || "Pas encore de description liée. Ouvre le fichier pour le parcourir.";
    const moduleTag = doc.module
      ? `<span class="tag doc-module">${esc(doc.module_label ? `Module ${doc.module} · ${doc.module_label}` : `Module ${doc.module}`)}</span>`
      : "";
    const relatedTag = doc.related?.length
      ? `<span class="tag">${doc.related.length} référence${doc.related.length > 1 ? "s" : ""}</span>`
      : "";
    return `<article class="doc-card">
      <div class="doc-card-top"><span class="doc-kind ${meta.className}">${meta.label}</span><span class="doc-size">${formatBytes(doc.size)}</span></div>
      <button class="doc-title-button" type="button" onclick="HelixUI.openDocument(${Number(doc.id)})">${esc(doc.title)}</button>
      <p class="doc-desc">${esc(description)}</p>
      <div class="doc-tags">${moduleTag}${relatedTag}</div>
      <footer class="doc-card-foot"><span class="doc-date">${formatDate(doc.created_at, { dateOnly: true })}</span><a class="btn btn-small" href="/api/documents/${Number(doc.id)}/file" target="_blank" rel="noreferrer">${icons.documents}<span>Ouvrir</span></a></footer>
    </article>`;
  }

  async function viewDocuments(seq = state.refreshSeq) {
    const page = document.getElementById("pageView");
    showSkeleton(page, "Chargement des documents");
    const docs = await api("/api/documents");
    if (seq !== state.refreshSeq) return; // a newer refresh owns the page
    state.documents = docs;
    const counts = { all: docs.length, pdf: 0, markdown: 0, image: 0, word: 0, other: 0 };
    for (const doc of docs) counts[documentKind(doc)] += 1;
    if (state.documentKind !== "all" && !counts[state.documentKind]) state.documentKind = "all";
    const filters = [
      ["all", "Tous"],
      ["pdf", "PDF"],
      ["markdown", "Markdown"],
      ["image", "Images"],
      ["word", "Word"],
      ["other", "Autres"],
    ].filter(([key]) => key === "all" || counts[key] > 0);
    const withDescription = docs.filter((doc) => doc.description).length;
    const modules = new Set(docs.map((doc) => doc.module).filter(Boolean)).size;
    const totalSize = docs.reduce((sum, doc) => sum + (Number(doc.size) || 0), 0);

    page.innerHTML = `${pageHeader(
      "Documents",
      "Tes fichiers, notes et cours — avec une description tirée de ton vault Obsidian et du dossier Epsic.",
      '<span class="docs-count" id="documentCount"></span>',
    )}
      <section class="docs-stats" aria-label="Résumé des documents">
        <div class="docs-stat"><strong>${docs.length}</strong><span>documents</span></div>
        <div class="docs-stat"><strong>${withDescription}</strong><span>descriptions liées</span></div>
        <div class="docs-stat"><strong>${modules}</strong><span>modules</span></div>
        <div class="docs-stat"><strong>${formatBytes(totalSize)}</strong><span>taille totale</span></div>
      </section>
      <div class="docs-toolbar">
        <label class="search-bar docs-search">${icons.search}<span class="visually-hidden">Rechercher des documents</span><input id="documentSearch" type="search" placeholder="Nom, description, module…"></label>
        <div class="docs-filters" role="group" aria-label="Filtrer par type">${filters.map(([key, label]) => `<button class="filter-tab" type="button" data-doc-filter="${key}" aria-pressed="${key === state.documentKind}">${label} <span>${counts[key]}</span></button>`).join("")}</div>
        <label class="docs-sort"><span>Trier</span><select id="documentSort"><option value="recent">Récents</option><option value="name">Nom A–Z</option><option value="size">Taille</option></select></label>
      </div>
      <div id="documentList" class="docs-grid" aria-live="polite"></div>`;

    const render = () => {
      const query = document.getElementById("documentSearch").value.toLocaleLowerCase("fr").trim();
      const sort = document.getElementById("documentSort").value;
      let found = docs.filter((doc) => {
        if (state.documentKind !== "all" && documentKind(doc) !== state.documentKind) return false;
        if (!query) return true;
        const haystack = `${doc.title} ${doc.description || ""} ${doc.module || ""} ${doc.module_label || ""} ${doc.mime || ""}`;
        return haystack.toLocaleLowerCase("fr").includes(query);
      });
      if (sort === "name") found = [...found].sort((a, b) => a.title.localeCompare(b.title, "fr"));
      else if (sort === "size") found = [...found].sort((a, b) => (Number(b.size) || 0) - (Number(a.size) || 0));
      else found = [...found].sort((a, b) => String(b.created_at).localeCompare(String(a.created_at)));
      document.getElementById("documentCount").textContent = `${found.length} document${found.length > 1 ? "s" : ""}`;
      document.querySelectorAll("[data-doc-filter]").forEach((button) => {
        button.setAttribute("aria-pressed", String(button.dataset.docFilter === state.documentKind));
      });
      document.getElementById("documentList").innerHTML = found.map(documentCard).join("")
        || `<div class="empty-state docs-empty"><strong>Aucun document ne correspond.</strong><p>Essaie un autre mot ou retire le filtre de type.</p><button class="btn" type="button" onclick="document.getElementById('documentSearch').value='';HelixUI.setDocumentFilter('all')">Tout afficher</button></div>`;
    };

    document.getElementById("documentSearch").addEventListener("input", render);
    document.getElementById("documentSort").addEventListener("change", render);
    document.querySelectorAll("[data-doc-filter]").forEach((button) => {
      button.addEventListener("click", () => {
        state.documentKind = button.dataset.docFilter;
        render();
      });
    });
    render();
  }

  function setDocumentFilter(kind) {
    state.documentKind = kind;
    const search = document.getElementById("documentSearch");
    if (search) search.value = "";
    const page = document.getElementById("pageView");
    if (page && state.documents?.length) {
      // Re-render without another network round-trip.
      page.querySelectorAll("[data-doc-filter]").forEach((button) => {
        button.setAttribute("aria-pressed", String(button.dataset.docFilter === kind));
      });
      const event = new Event("input");
      search?.dispatchEvent(event);
    }
  }

  async function openDocument(id) {
    const doc = (state.documents || []).find((item) => Number(item.id) === Number(id));
    if (!doc) return toast("Document introuvable. Actualise la page.");
    const kind = documentKind(doc);
    const meta = DOCUMENT_KINDS[kind];
    const fileUrl = `/api/documents/${Number(doc.id)}/file`;
    let preview = "";
    if (kind === "image") {
      preview = `<img class="doc-preview-image" src="${fileUrl}" alt="Aperçu de ${esc(doc.title)}">`;
    } else if (kind === "pdf") {
      preview = `<iframe class="doc-preview" src="${fileUrl}#view=FitH" title="Aperçu de ${esc(doc.title)}"></iframe>`;
    } else if (kind === "markdown") {
      preview = '<div class="doc-preview-text" id="docPreviewText"><span class="doc-preview-loading">Chargement de l’aperçu…</span></div>';
    } else {
      preview = `<div class="doc-preview-fallback">${icons.documents}<p>Ce format ne s’affiche pas dans le navigateur. Ouvre le fichier pour le consulter.</p></div>`;
    }
    const related = (doc.related || []).map((item) =>
      `<li><strong>${esc(item.title)}</strong><span>${esc(item.excerpt || "")}</span></li>`,
    ).join("");
    const dialog = document.createElement("dialog");
    dialog.className = "doc-dialog";
    dialog.innerHTML = `<div class="dialog-panel">
      <header class="dialog-head">
        <div><span class="doc-kind ${meta.className}">${meta.label}</span><h2>${esc(doc.title)}</h2><p>${formatBytes(doc.size)}${doc.module ? ` · Module ${esc(doc.module)}${doc.module_label ? ` — ${esc(doc.module_label)}` : ""}` : ""} · ${formatDate(doc.created_at, { dateOnly: true })}</p></div>
        <button class="btn btn-icon btn-quiet" type="button" aria-label="Fermer" onclick="this.closest('dialog').close();this.closest('dialog').remove()">${icons.close}<span>Fermer</span></button>
      </header>
      <div class="dialog-body">
        ${doc.description ? `<p class="doc-dialog-description">${esc(doc.description)}</p>` : ""}
        ${preview}
        ${related ? `<h3 class="panel-title">Références</h3><ul class="doc-related">${related}</ul>` : ""}
        <div class="doc-dialog-actions"><a class="btn btn-primary" href="${fileUrl}" target="_blank" rel="noreferrer">${icons.documents}<span>Ouvrir le fichier</span></a></div>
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
    if (kind === "markdown") {
      try {
        const response = await fetch(fileUrl, { credentials: "same-origin" });
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        const text = await response.text();
        const target = document.getElementById("docPreviewText");
        if (target) target.textContent = text.slice(0, 60000);
      } catch (failure) {
        const target = document.getElementById("docPreviewText");
        if (target) target.textContent = `Aperçu indisponible : ${failure.message}`;
      }
    }
  }

  async function viewNotes(seq = state.refreshSeq) {
    const page = document.getElementById("pageView");
    showSkeleton(page, "Chargement des notes");
    const notes = await api("/api/notes");
    if (seq !== state.refreshSeq) return; // a newer refresh owns the page
    page.innerHTML = `${pageHeader("Notes", "Capture tes idées et garde-les près des cours et documents.")}
      <div class="settings-grid">
        <section class="settings-panel"><h2>Écrire une note</h2><p>Tu peux utiliser le Markdown simple.</p>
          <form id="noteForm"><label class="form-field">Titre<input id="noteTitle" maxlength="160" placeholder="Titre de la note"></label><label class="form-field form-field-spaced">Contenu<textarea id="noteBody" rows="5" placeholder="Écrire une idée, un rappel ou un résumé…"></textarea></label><div class="settings-actions"><button class="btn btn-primary" type="submit">Enregistrer la note</button></div></form>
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

  async function viewSettings(seq = state.refreshSeq) {
    const page = document.getElementById("pageView");
    showSkeleton(page, "Chargement des réglages");
    const [config, sources, settings, readiness, notices, notifyStatus] = await Promise.all([
      api("/api/config"),
      api("/api/sources"),
      api("/api/settings"),
      api("/api/readiness"),
      optionalApi("/api/notifications?limit=30"),
      loadNotifyStatus(),
    ]);
    const readinessLabel = { ok: "Prêt", warn: "À vérifier", missing: "Manquant" };
    const readinessRow = (check) => `<div class="settings-source"><span class="source-dot ${check.status === "missing" ? "is-error" : check.status === "ok" ? "" : "is-warn"}" aria-hidden="true"></span><span class="settings-source-copy"><span class="settings-source-name"><span class="visually-hidden">${readinessLabel[check.status] || "État"} : </span>${esc(check.label)}</span><span class="settings-source-detail">${esc(check.detail)}</span>${check.action ? `<span class="settings-source-detail">${esc(check.action)}</span>` : ""}</span></div>`;
    const problems = readiness.checks.filter((check) => check.status !== "ok");
    const passing = readiness.checks.filter((check) => check.status === "ok");
    if (seq !== state.refreshSeq) return; // a newer refresh owns the page
    page.innerHTML = `${pageHeader("Réglages", "Rappels, calendrier, sources et état du hub.")}
      <div class="settings-grid">
        ${notificationsPanel(notices || [], notifyStatus, { limit: 3, settings: true })}
        <section class="settings-panel"><h2>${icons.calendar}Calendrier</h2><p>Le flux ICS est en lecture seule. Abonne-toi depuis ton agenda pour voir tes échéances partout.</p><label class="form-field">Lien du calendrier<input id="calendarUrl" readonly value="${esc(config.calendar_url)}" aria-describedby="calendarHint"></label><p class="field-hint" id="calendarHint">Lien privé : il donne accès à ton agenda, ne le partage pas.</p><div class="settings-actions"><button class="btn" type="button" onclick="HelixUI.copyCalendarUrl()">Copier le lien ICS</button></div><p class="settings-source-detail settings-note">Fuseau : ${esc(config.timezone)}</p></section>
        ${syncPanel(config)}
        ${renderSourcesPanel(sources)}
        <section class="settings-panel"><h2>${icons.check}État du hub</h2><p>${plural(readiness.ok, "point prêt", "points prêts")} · ${readiness.warnings} à vérifier · ${plural(readiness.missing, "manquant")}</p>
          <div class="activity-list">${problems.map(readinessRow).join("") || '<div class="empty-state"><strong>Tout est prêt.</strong><p>Aucun point à vérifier sur le hub.</p></div>'}</div>
          ${passing.length ? `<details class="disclosure"><summary>Voir ${plural(passing.length, "vérification réussie", "vérifications réussies")}</summary><div class="activity-list">${passing.map(readinessRow).join("")}</div></details>` : ""}
          <details class="disclosure"><summary>Diagnostic technique</summary><p class="settings-source-detail">Le serveur lance une synchro au démarrage puis selon la fréquence configurée.</p><pre class="item-summary">${esc(JSON.stringify(settings, null, 2))}</pre></details>
        </section>
      </div>`;
    bindNotifyForm();
  }

  // Sync frequency (GET /api/config → sync_interval_minutes). Each choice saves on change.
  function syncPanel(config) {
    const current = Number(config.sync_interval_minutes);
    const choices = [...new Set([15, 20, 30, current].filter(Number.isFinite))].sort((a, b) => a - b);
    return `<section class="settings-panel" id="syncPanel">
      <h2>${icons.sync}Synchronisation</h2>
      <p>Helix va chercher les nouveautés de tes sources à cette fréquence, tant que le serveur tourne.</p>
      <fieldset class="sync-choices"><legend class="visually-hidden">Fréquence de synchronisation</legend>
        ${choices.map((minutes) => `<label class="sync-choice"><input type="radio" name="syncInterval" value="${minutes}" ${minutes === current ? "checked" : ""} onchange="HelixUI.saveSyncInterval(this)"><span>${minutes} min</span></label>`).join("")}
      </fieldset>
      <div class="settings-actions"><button class="btn" type="button" onclick="HelixUI.syncAll(this)">${icons.sync}<span>Synchroniser maintenant</span></button></div>
    </section>`;
  }

  async function saveSyncInterval(input) {
    try {
      await api("/api/settings", { method: "PUT", body: JSON.stringify({ sync_interval_minutes: Number(input.value) }) });
      toast(`Synchronisation toutes les ${input.value} min.`);
    } catch (failure) {
      toast(failure.message);
      refresh({ quiet: true }); // redessine le choix réellement enregistré
    }
  }

  // Réglages slot 3 of 4 (after Notifications and Calendrier, before État du hub).
  // The feature/sources-ui branch replaces this function's body; keep the
  // signature and the outer <section class="settings-panel" id="sourcesPanel">.
  function renderSourcesPanel(sources) {
    state.sources = sources;
    const errors = sources.filter((source) => source.enabled && source.last_status === "error").length;
    return `<section class="settings-panel" id="sourcesPanel" aria-labelledby="sourcesHeading"><h2 id="sourcesHeading">${icons.inbox}Sources de données</h2>
      <p>Calendriers ICS (Moodle, Outlook) et dossiers du serveur. Les liens secrets ne sont jamais réaffichés.</p>
      <div class="stats-line"><span><strong>${sources.length}</strong> source(s)</span><span><strong>${errors}</strong> erreur(s)</span></div>
      <div class="activity-list">${sources.map(sourceRow).join("") || sourcesEmptyState()}</div>
      <div class="settings-actions">
        <button class="btn" type="button" onclick="HelixUI.openSourceDialog()">${icons.add}<span>Ajouter une source</span></button>
        ${sources.length ? `<button class="btn" type="button" onclick="HelixUI.syncAll(this)">${icons.sync}<span>Synchroniser toutes les sources</span></button>` : ""}
      </div>
    </section>`;
  }

  function copyCalendarUrl() {
    const input = document.getElementById("calendarUrl");
    if (!input) return;
    input.select();
    navigator.clipboard?.writeText(input.value)
      .then(() => toast("Lien du calendrier copié."))
      .catch(() => toast("Sélectionne le lien puis copie-le."));
  }

  function copyNtfyUrl() {
    const target = [...document.querySelectorAll("#pageView .settings-source-detail")]
      .find((node) => node.textContent.includes("ntfy"));
    if (!target) return;
    navigator.clipboard?.writeText(target.textContent)
      .then(() => toast("URL copiée."))
      .catch(() => toast("Sélectionne le texte puis copie-le."));
  }

  async function autoSetupNtfy(button) {
    const old = button.textContent;
    button.disabled = true;
    button.textContent = "Enregistrement…";
    try {
      const result = await api("/api/config/ntfy", { method: "POST", body: JSON.stringify({}) });
      toast(`Sujet ntfy enregistré. Abonne-toi à ${result.url}.`);
      setTimeout(() => viewSettings(), 1500);
    } catch (failure) {
      toast(failure.message);
    } finally {
      button.disabled = false;
      button.textContent = old;
    }
  }

  async function syncOne(id, button) {
    const old = button.textContent;
    button.disabled = true;
    button.textContent = "Synchro…";
    try {
      const result = await api(`/api/sources/${id}/sync`, { method: "POST" });
      toast(sourceSyncText(result.source?.name || "Source", result.sync));
      await refresh();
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
    button.textContent = "Synchronisation…";
    try {
      const result = await api("/api/sync", { method: "POST" });
      if (!result.sources) {
        toast("Aucune source active à synchroniser.");
      } else if (result.status === "running") {
        toast("Synchronisation en cours. Helix actualisera les données à la fin.");
      } else {
        const t = result.totals || {};
        toast(`${result.sources} source${result.sources === 1 ? "" : "s"} : ${t.new || 0} nouveau${t.new === 1 ? "" : "x"}, ${t.updated || 0} mis à jour${t.errors ? `, ${t.errors} en erreur` : ""}.`);
      }
      await refresh();
    } catch (failure) {
      toast(`La synchronisation a échoué : ${failure.message}`);
    } finally {
      button.disabled = false;
      button.innerHTML = old;
    }
  }


  // Status of the reminder channels. Prefers the dedicated endpoint, falls back to /api/config.
  async function loadNotifyStatus() {
    const full = await optionalApi("/api/notifications/settings");
    if (full && typeof full === "object" && full.status) {
      const settings = full.settings || {};
      return {
        ...settings,
        ...full.status,
        in_quiet_hours: Boolean(full.status.quiet_now),
        lead_days: Array.isArray(settings.lead_days) ? settings.lead_days.join(",") : settings.lead_days,
        lead_days_list: Array.isArray(settings.lead_days) ? settings.lead_days : null,
        editable: true,
      };
    }
    const config = await optionalApi("/api/config");
    return config ? { ntfy_configured: Boolean(config.ntfy_configured), partial: true } : null;
  }

  const NOTICE_STATUS = {
    sent: ["Envoyée", "is-good", "check"],
    delivered: ["Envoyée", "is-good", "check"],
    pending: ["Programmée", "is-pending", "clock"],
    sending: ["Envoi en cours", "is-pending", "clock"],
    scheduled: ["Programmée", "is-pending", "clock"],
    failed: ["Échec", "is-error", "alert"],
    error: ["Échec", "is-error", "alert"],
    skipped: ["Ignorée", "", "bellOff"],
    quiet: ["Heures calmes", "", "moon"],
    cancelled: ["Annulée", "", "bellOff"],
  };

  function noticeRow(notice, { compact = false } = {}) {
    const [label, tone, icon] = NOTICE_STATUS[notice.status] || [notice.status || "Inconnue", "", "bell"];
    const when = notice.sent_at || notice.scheduled_at || notice.created_at;
    const stateClass = notice.status === "skipped" || notice.status === "cancelled" ? "is-muted"
      : tone === "is-good" ? "is-sent" : tone === "is-error" ? "is-failed" : tone === "is-pending" ? "is-pending" : "";
    const channel = { ntfy: "ntfy", desktop: "Bureau" }[notice.channel] || notice.channel || "";
    const kind = { reminder: "Rappel", overdue: "Échéance dépassée", digest: "Résumé du jour", test: "Test" }[notice.kind] || "";
    const urgency = Number(notice.priority) >= 5 ? '<span class="tag is-error">Urgent</span>'
      : Number(notice.priority) === 4 ? '<span class="tag is-pending">Bientôt</span>' : "";
    const open = notice.task_id ? `<button class="btn btn-small btn-quiet" type="button" aria-label="Voir la tâche : ${esc(notice.title)}" onclick="HelixUI.openTask(${Number(notice.task_id)})">Voir la tâche</button>` : "";
    return `<div class="notice-row ${stateClass}">
      ${icons[icon]}
      <div class="notice-copy">
        <div class="notice-title">${esc(notice.title)}</div>
        ${notice.body ? `<div class="notice-body">${esc(String(notice.body).slice(0, 160))}</div>` : ""}
        ${notice.error && tone === "is-error" ? `<div class="settings-error">${esc(String(notice.error).slice(0, 200))}</div>` : ""}
        <div class="item-meta"><span class="tag ${tone}">${esc(label)}</span>${urgency}${!compact && kind ? `<span class="tag">${esc(kind)}</span>` : ""}${!compact && channel ? `<span class="tag">${esc(channel)}</span>` : ""}</div>
      </div>
      <div class="notice-side">
        ${when ? `<time class="notice-when" datetime="${esc(when)}">${formatDate(when)}</time>` : ""}
        ${open}
      </div>
    </div>`;
  }

  function notifyStatusBlock(status, settings) {
    if (!status) {
      return `<div class="notify-status"><span class="source-dot is-off" aria-hidden="true"></span><span class="notify-status-copy"><strong>État inconnu</strong><span>Le serveur ne donne pas l’état des rappels.</span></span></div>`;
    }
    const configured = Boolean(status.ntfy_configured);
    const enabled = configured && status.ntfy_enabled !== false;
    const quiet = status.quiet_start && status.quiet_end ? `Heures calmes ${esc(status.quiet_start)}–${esc(status.quiet_end)}` : "";
    const inQuiet = status.in_quiet_hours ? " · en cours" : "";
    const title = !configured ? "ntfy non configuré" : enabled ? "ntfy actif" : "ntfy en pause";
    const detail = !configured
      ? "Lance <code>helix connect</code> sur le serveur pour relier ton téléphone."
      : [quiet ? quiet + inQuiet : "", status.lead_days ? `Rappels ${esc(String(status.lead_days).replaceAll(",", "/"))} j avant` : ""].filter(Boolean).join(" · ") || "Les rappels partent vers ton téléphone.";
    const toggle = settings && configured && typeof status.ntfy_enabled === "boolean"
      ? `<label class="switch"><input type="checkbox" role="switch" ${enabled ? "checked" : ""} onchange="HelixUI.toggleNotify(this,'ntfy_enabled')"><span>Rappels ntfy</span></label>`
      : "";
    const desktop = settings && typeof status.desktop === "boolean"
      ? `<label class="switch"><input type="checkbox" role="switch" ${status.desktop ? "checked" : ""} onchange="HelixUI.toggleNotify(this,'desktop')"><span>Notifications du bureau</span></label>`
      : "";
    return `<div class="notify-status">
      <span class="source-dot ${!configured ? "is-off" : enabled ? (status.in_quiet_hours ? "is-warn" : "") : "is-warn"}" aria-hidden="true"></span>
      <span class="notify-status-copy"><strong>${title}</strong><span>${detail}</span></span>
      ${toggle || desktop ? `<span class="notify-status-switches">${toggle}${desktop}</span>` : ""}
    </div>`;
  }

  function notificationsPanel(notices, status, { limit = 5, compact = false, settings = false, exclude = new Set() } = {}) {
    // Skipped reminders (superseded by "Reporter d'un jour") are noise on Today; Réglages shows them muted.
    // On Today, reminders about tasks already listed in "À décider" would repeat them.
    const shown = settings ? notices : notices.filter((notice) => notice.status !== "skipped" && !exclude.has(Number(notice.task_id)));
    const recent = shown.slice(0, limit);
    const older = settings ? shown.slice(limit) : [];
    const pending = typeof status?.pending === "number"
      ? status.pending
      : notices.filter((notice) => notice.status === "pending" || notice.status === "scheduled").length;
    const list = recent.map((notice) => noticeRow(notice, { compact })).join("")
      || `<div class="empty-state"><strong>Aucun rappel pour l’instant.</strong><p>Helix t’avertit 7, 3 et 1 jour avant une échéance, hors heures calmes.</p></div>`;
    const tag = settings ? "section class=\"settings-panel\"" : "section class=\"panel\"";
    const head = settings
      ? `<h2 id="notifyHeading">${icons.bell}Notifications</h2><p>Rappels envoyés par ntfy et sur le bureau. Rien n’est supprimé si un envoi échoue.</p>`
      : `<header class="panel-header"><div><h2 class="panel-title" id="notifyHeading">${icons.bell}Rappels</h2><p class="panel-description">${pending ? `${pending} rappel${pending === 1 ? "" : "s"} programmé${pending === 1 ? "" : "s"}` : "Derniers rappels envoyés."}</p></div>${compact ? `<button class="btn btn-small btn-quiet" type="button" onclick="HelixUI.navigate('settings')">Réglages</button>` : ""}</header>`;
    return `<${tag} aria-labelledby="notifyHeading">
      ${head}
      ${notifyStatusBlock(status, settings)}
      ${settings
        ? `${status?.editable ? notifyForm(status) : ""}
          <div class="notice-actions"><button class="btn" type="button" onclick="HelixUI.testNotify(this)">${icons.bell}<span>Envoyer une notification test</span></button></div>
          <h3 class="notify-form-title notify-history-title">Derniers rappels</h3>
          <div class="list">${list}</div>
          ${older.length ? `<details class="disclosure"><summary>Voir ${plural(older.length, "rappel précédent", "rappels précédents")}</summary><div class="list">${older.map((notice) => noticeRow(notice)).join("")}</div></details>` : ""}`
        : `<div class="list">${list}</div>`}
    </section>`;
  }

  // Advanced reminder settings (Réglages only). Switches save at once; times and days save with the form.
  function notifyForm(status) {
    const timeValue = (value) => (/^\d{2}:\d{2}$/.test(String(value || "")) ? esc(value) : "");
    const days = (status.lead_days_list || []).join(", ");
    const sw = (key, label, checked) =>
      `<label class="switch"><input type="checkbox" role="switch" ${checked ? "checked" : ""} onchange="HelixUI.toggleNotify(this,'${key}')"><span>${label}</span></label>`;
    return `<form class="notify-form" id="notifyForm" novalidate>
      <h3 class="notify-form-title">Réglages des rappels</h3>
      <div class="notify-switches">
        ${typeof status.digest_enabled === "boolean" ? sw("digest_enabled", "Résumé quotidien", status.digest_enabled) : ""}
        ${typeof status.ntfy_actions === "boolean" ? sw("ntfy_actions", "Boutons Terminer / Reporter dans la notification", status.ntfy_actions) : ""}
      </div>
      <div class="form-grid">
        <label class="form-field">Heure du résumé
          <input name="digest_time" type="time" value="${timeValue(status.digest_time)}" ${status.digest_enabled === false ? "disabled" : ""}>
        </label>
        <label class="form-field">Jours de rappel avant l’échéance
          <input name="lead_days" inputmode="numeric" autocomplete="off" value="${esc(days)}" placeholder="7, 3, 1" aria-describedby="leadDaysHint">
          <span class="field-hint" id="leadDaysHint">De 0 à 60, séparés par des virgules (10 au maximum).</span>
        </label>
        <label class="form-field">Heures calmes : début
          <input name="quiet_start" type="time" value="${timeValue(status.quiet_start)}" aria-describedby="quietHint">
        </label>
        <label class="form-field">Heures calmes : fin
          <input name="quiet_end" type="time" value="${timeValue(status.quiet_end)}" aria-describedby="quietHint">
        </label>
      </div>
      <p class="field-hint" id="quietHint">Laisse les deux heures vides pour désactiver les heures calmes.</p>
      <p class="field-hint">Les interrupteurs s’appliquent tout de suite ; les heures et les jours, avec le bouton.</p>
      <div class="form-error" id="notifyFormError" role="alert"></div>
      <div class="form-actions"><button class="btn btn-primary" type="submit">${icons.check}<span>Enregistrer les rappels</span></button></div>
    </form>`;
  }

  function bindNotifyForm() {
    const form = document.getElementById("notifyForm");
    if (!form) return;
    // Unsaved edits pause background refreshes (see userIsEditing).
    form.addEventListener("input", () => { form.dataset.dirty = "1"; });
    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      const error = document.getElementById("notifyFormError");
      const submit = form.querySelector('[type="submit"]');
      const values = new FormData(form);
      error.textContent = "";
      const rawDays = String(values.get("lead_days") || "").trim();
      const parts = rawDays ? rawDays.split(/[\s,;/]+/).filter(Boolean) : [];
      if (parts.some((part) => !/^\d+$/.test(part))) {
        error.textContent = "Jours de rappel : écris des nombres entiers séparés par des virgules, par exemple 7, 3, 1.";
        form.elements.lead_days.focus();
        return;
      }
      const quietStart = String(values.get("quiet_start") || "");
      const quietEnd = String(values.get("quiet_end") || "");
      if (Boolean(quietStart) !== Boolean(quietEnd)) {
        error.textContent = "Heures calmes : remplis le début et la fin, ou laisse les deux vides.";
        form.elements[quietStart ? "quiet_end" : "quiet_start"].focus();
        return;
      }
      const body = {
        lead_days: parts.map(Number),
        quiet_start: quietStart,
        quiet_end: quietEnd,
      };
      if (!form.elements.digest_time.disabled && values.get("digest_time")) body.digest_time = String(values.get("digest_time"));
      const previous = submit.innerHTML;
      submit.disabled = true;
      submit.textContent = "Enregistrement…";
      try {
        await api("/api/notifications/settings", { method: "PUT", body: JSON.stringify(body) });
        toast("Réglages des rappels enregistrés.");
        delete form.dataset.dirty;
        await refresh({ quiet: true });
      } catch (failure) {
        error.textContent = failure.message;
        submit.disabled = false;
        submit.innerHTML = previous;
      }
    });
  }

  function openTask(id) {
    state.focusTask = Number(id);
    navigate("today");
  }

  async function toggleNotify(input, key) {
    const wanted = input.checked;
    input.disabled = true;
    try {
      await api("/api/notifications/settings", { method: "PUT", body: JSON.stringify({ [key]: wanted }) });
      const label = { desktop: "Notifications du bureau", digest_enabled: "Résumé quotidien", ntfy_actions: "Boutons dans la notification" }[key] || "Rappels ntfy";
      toast(`${label} ${wanted ? "activés" : "en pause"}.`);
      await refresh({ quiet: true });
    } catch (failure) {
      input.checked = !wanted;
      input.disabled = false;
      const inline = document.getElementById("notifyFormError");
      if (inline) inline.textContent = failure.message;
      toast(`Le réglage n’a pas pu être changé : ${failure.message}`);
    }
  }

  async function testNotify(button) {
    const old = button.innerHTML;
    button.disabled = true;
    button.textContent = "Envoi…";
    try {
      await api("/api/notifications/test", { method: "POST" });
      toast("Notification test envoyée.");
      if (state.view === "settings") setTimeout(() => refresh({ quiet: true }), 800);
    } catch (failure) {
      toast(failure.message);
    } finally {
      button.disabled = false;
      button.innerHTML = old;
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

  // Deep links from ntfy: /?task=<id> highlights a task on Today, /?view=<name> opens a view.
  function readDeepLink() {
    const params = new URLSearchParams(location.search);
    if (!params.has("task") && !params.has("view")) return;
    const view = params.get("view");
    const task = Number(params.get("task"));
    if (Number.isInteger(task) && task > 0) {
      state.view = "today";
      state.focusTask = task;
    } else if (VIEWS.includes(view)) {
      state.view = view;
    } else {
      state.view = "today";
    }
    history.replaceState(null, "", location.pathname + location.hash);
  }

  function focusTaskRow() {
    const id = state.focusTask;
    if (!id || state.view !== "today") return;
    state.focusTask = null;
    const row = document.querySelector(`#pageView [data-task-id="${id}"]`);
    if (!row) return;
    row.classList.add("is-focused");
    const reduce = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
    row.scrollIntoView({ block: "center", behavior: reduce ? "auto" : "smooth" });
    row.querySelector("button")?.focus({ preventScroll: true });
    setTimeout(() => row.classList.remove("is-focused"), 4000);
  }

  async function boot() {
    readDeepLink();
    try {
      state.user = await api("/api/me");
      await showApp();
    } catch (failure) {
      if (failure.unauthorized) showLogin();
      else showOffline(failure.message);
    }
  }

  // ---------- Sources (Réglages + Today empty state) ----------
  // Self-contained block: the API never returns ICS URLs, only `location`
  // (host hint for feeds, folder path for local sources).

  function sourceSyncText(name, sync) {
    if (!sync) return `${name} : synchronisation lancée.`;
    if (sync.status === "running") return `${name} : synchronisation en cours, Helix actualisera à la fin.`;
    if (sync.status === "queued") return `${name} : enregistrée, elle sera lue à la prochaine synchronisation.`;
    if (sync.status === "error") return `${name} : échec — ${sync.error || "erreur inconnue"}`;
    const parts = [];
    if (sync.new) parts.push(`${sync.new} nouveau${sync.new === 1 ? "" : "x"}`);
    if (sync.updated) parts.push(`${sync.updated} mis à jour`);
    if (!parts.length) parts.push("rien de nouveau");
    return `${name} : ${parts.join(", ")}.`;
  }

  function sourceRow(source) {
    const counts = source.kind === "ics"
      ? `${Number(source.events || 0)} événement${source.events === 1 ? "" : "s"}`
      : `${Number(source.items || 0)} fichier${source.items === 1 ? "" : "s"}`;
    const synced = source.last_sync_at ? `synchronisé ${formatDate(source.last_sync_at)}` : "pas encore synchronisé";
    const dot = !source.enabled ? "is-off" : source.last_status === "error" ? "is-error" : "";
    return `<div class="settings-source source-admin-row${source.enabled ? "" : " is-disabled"}" data-source-id="${Number(source.id)}">
      <span class="source-dot ${dot}"></span>
      <span class="settings-source-copy">
        <span class="settings-source-name">${dot === "is-error" ? '<span class="visually-hidden">Erreur : </span>' : ""}${esc(source.name)}</span>
        <span class="settings-source-detail">${esc(source.kind_label || source.kind)} · ${esc(source.location || "")}${source.category ? ` · ${esc(source.category)}` : ""}</span>
        <span class="settings-source-detail">${counts} · ${synced}${source.enabled ? "" : " · désactivée"}</span>
        ${source.last_error ? `<span class="settings-error">${esc(source.last_error)}</span>` : ""}
      </span>
      <span class="source-admin-actions">
        <label class="source-switch" title="Inclure dans la synchro automatique"><input type="checkbox" ${source.enabled ? "checked" : ""} onchange="HelixUI.toggleSource(${Number(source.id)}, this)"><span>Active</span></label>
        <button class="btn btn-small" type="button" onclick="HelixUI.syncOne(${Number(source.id)},this)">Synchroniser</button>
        <button class="btn btn-small btn-quiet source-remove" type="button" onclick="HelixUI.removeSource(${Number(source.id)})">Retirer</button>
      </span>
    </div>`;
  }

  function sourcesEmptyState() {
    return `<div class="empty-state sources-empty"><strong>Aucune source : ajoute ton agenda Moodle ou Outlook.</strong>
      <p>Helix lira tes échéances et événements, puis te les rappellera.</p>
      <button class="btn btn-small empty-action" type="button" onclick="HelixUI.openSourceDialog()">${icons.add}<span>Ajouter une source</span></button></div>`;
  }

  async function openSourceDialog() {
    document.getElementById("sourceDialog")?.remove();
    const dialog = document.createElement("dialog");
    dialog.id = "sourceDialog";
    dialog.className = "source-dialog";
    dialog.setAttribute("aria-labelledby", "sourceDialogTitle");
    let folders = { configured: false, folders: [] };
    let categories = [];
    try {
      [folders, categories] = await Promise.all([
        optionalApi("/api/sources/folders").then((value) => value || folders),
        state.categories ? Promise.resolve(state.categories) : api("/api/categories"),
      ]);
      state.categories = categories;
    } catch (failure) {
      toast(failure.message);
    }
    const folderOptions = (folders.folders || []).map((folder) =>
      `<option value="${esc(folder.path)}">${esc(folder.label)}</option>`).join("");
    dialog.innerHTML = `<form class="task-form source-form" id="sourceForm" novalidate>
      <header class="task-form-head"><div><h2 id="sourceDialogTitle">Ajouter une source</h2><p>Helix la synchronise tout de suite, puis automatiquement.</p></div>
        <button class="btn btn-icon btn-quiet" type="button" aria-label="Fermer" data-close>${icons.close}<span>Fermer</span></button></header>
      <fieldset class="source-kind" aria-label="Type de source">
        <label><input type="radio" name="kind" value="ics" checked><span><strong>Calendrier ICS</strong><small>Moodle, Outlook, Google…</small></span></label>
        <label><input type="radio" name="kind" value="local"><span><strong>Dossier</strong><small>Notes, PDF du serveur</small></span></label>
      </fieldset>
      <div class="form-grid">
        <label class="form-field">Nom<input name="name" maxlength="80" required placeholder="Ex. Moodle EPSIC" autocomplete="off"></label>
        <label class="form-field">Catégorie (facultative)<input name="category" maxlength="40" list="sourceCategories" placeholder="Ex. École" autocomplete="off"></label>
      </div>
      <datalist id="sourceCategories">${(categories || []).map((category) => `<option value="${esc(category.name)}">`).join("")}</datalist>
      <div class="source-kind-ics">
        <label class="form-field">Adresse du calendrier
          <span class="secret-input"><input name="url" type="password" inputmode="url" autocomplete="off" spellcheck="false" placeholder="https://… ou webcal://…">
          <button class="btn btn-small btn-quiet" type="button" data-reveal aria-pressed="false">Afficher</button></span>
        </label>
        <details class="source-help"><summary>Où trouver ce lien ?</summary>
          <p><strong>Moodle</strong> : Calendrier → « Exporter le calendrier » → choisis les événements et la période → « Obtenir l'URL du calendrier », puis copie le lien.</p>
          <p><strong>Outlook</strong> : Paramètres → Calendrier → Calendriers partagés → « Publier un calendrier » → copie le lien <em>ICS</em>.</p>
          <p>Ce lien est secret (il contient une clé d'accès) : Helix le garde sur le serveur et n'affiche ensuite que le nom du site.</p>
        </details>
      </div>
      <div class="source-kind-local" hidden>
        ${folders.configured && folderOptions
          ? `<label class="form-field">Dossier<select name="path">${folderOptions}</select></label>`
          : `<p class="settings-source-detail">Aucun dossier autorisé sur le serveur. Ajoute <code>[sources] local_roots = ["/chemin"]</code> dans <code>config.toml</code>, puis redémarre Helix.</p>`}
      </div>
      <p class="form-error" role="alert" hidden></p>
      <div class="form-actions"><button class="btn" type="button" data-close>Annuler</button><button class="btn btn-primary" type="submit">${icons.check}<span>Ajouter et synchroniser</span></button></div>
    </form>`;
    document.body.appendChild(dialog);
    const form = dialog.querySelector("form");
    const errorBox = form.querySelector(".form-error");
    const showError = (message) => {
      errorBox.textContent = message;
      errorBox.hidden = !message;
    };
    const syncKind = () => {
      const kind = form.querySelector('[name="kind"]:checked').value;
      form.querySelector(".source-kind-ics").hidden = kind !== "ics";
      form.querySelector(".source-kind-local").hidden = kind !== "local";
      showError("");
    };
    form.querySelectorAll('[name="kind"]').forEach((input) => input.addEventListener("change", syncKind));
    // Background refresh() must not re-render under an unsent form.
    form.addEventListener("input", () => { form.dataset.dirty = "1"; });
    form.querySelector("[data-reveal]").addEventListener("click", (event) => {
      const input = form.querySelector('[name="url"]');
      const reveal = input.type === "password";
      input.type = reveal ? "text" : "password";
      event.currentTarget.textContent = reveal ? "Masquer" : "Afficher";
      event.currentTarget.setAttribute("aria-pressed", String(reveal));
    });
    dialog.querySelectorAll("[data-close]").forEach((button) => button.addEventListener("click", () => dialog.close()));
    dialog.addEventListener("click", (event) => { if (event.target === dialog) dialog.close(); });
    dialog.addEventListener("close", () => dialog.remove(), { once: true });
    form.addEventListener("submit", async (event) => {
      event.preventDefault();
      const values = new FormData(form);
      const kind = values.get("kind");
      const body = {
        kind,
        name: String(values.get("name") || "").trim(),
        category: String(values.get("category") || "").trim() || null,
      };
      if (!body.name) return showError("Donne un nom à la source.");
      if (kind === "ics") {
        body.url = String(values.get("url") || "").trim();
        if (!/^(https|webcal):\/\//i.test(body.url)) return showError("L'adresse doit commencer par https:// ou webcal://.");
      } else {
        body.path = String(values.get("path") || "");
        if (!body.path) return showError("Aucun dossier disponible : configure local_roots sur le serveur.");
      }
      const submit = form.querySelector('[type="submit"]');
      submit.disabled = true;
      submit.textContent = "Ajout et première synchro…";
      showError("");
      try {
        const result = await api("/api/sources", { method: "POST", body: JSON.stringify(body) });
        delete form.dataset.dirty;
        dialog.close();
        toast(sourceSyncText(result.source?.name || body.name, result.sync));
        await refresh();
      } catch (failure) {
        showError(failure.message);
        submit.disabled = false;
        submit.innerHTML = `${icons.check}<span>Ajouter et synchroniser</span>`;
      }
    });
    dialog.showModal();
    form.querySelector('[name="name"]').focus();
  }

  function confirmDialog({ title, message, confirmLabel }) {
    return new Promise((resolve) => {
      const dialog = document.createElement("dialog");
      dialog.className = "confirm-dialog";
      dialog.setAttribute("aria-labelledby", "confirmTitle");
      dialog.innerHTML = `<form method="dialog" class="task-form">
        <header class="task-form-head"><div><h2 id="confirmTitle">${esc(title)}</h2><p>${esc(message)}</p></div></header>
        <div class="form-actions"><button class="btn" value="cancel" autofocus>Annuler</button><button class="btn btn-danger" value="ok">${esc(confirmLabel)}</button></div>
      </form>`;
      document.body.appendChild(dialog);
      dialog.addEventListener("close", () => {
        resolve(dialog.returnValue === "ok");
        dialog.remove();
      }, { once: true });
      dialog.showModal();
    });
  }

  async function removeSource(id) {
    const source = (state.sources || []).find((entry) => entry.id === id);
    const name = source?.name || `#${id}`;
    const count = Number(source?.items || 0);
    const ok = await confirmDialog({
      title: `Retirer « ${name} » ?`,
      message: `Ses ${count} élément${count === 1 ? "" : "s"} importé${count === 1 ? "" : "s"} (événements, fichiers et tâches liées) seront supprimés de Helix. La source d'origine n'est pas touchée.`,
      confirmLabel: "Retirer la source",
    });
    if (!ok) return;
    try {
      const result = await api(`/api/sources/${id}`, { method: "DELETE" });
      toast(`${result.name || name} retirée.`);
      await refresh();
    } catch (failure) {
      toast(failure.message);
    }
  }

  async function toggleSource(id, input) {
    input.disabled = true;
    try {
      const source = await api(`/api/sources/${id}`, { method: "PATCH", body: JSON.stringify({ enabled: input.checked }) });
      toast(source.enabled ? `${source.name} réactivée.` : `${source.name} ne sera plus synchronisée.`);
      await refresh();
    } catch (failure) {
      input.checked = !input.checked;
      toast(failure.message);
    } finally {
      input.disabled = false;
    }
  }

  window.HelixUI = {
    addNote,
    autoSetupNtfy,
    checkOverdueTasks,
    copyNtfyUrl,
    copyCalendarUrl,
    createTaskFromEvent,
    createTaskFromItem,
    deferOverdueReview,
    logout,
    markRead,
    navigate,
    openDocument,
    openItem,
    openTask,
    openTasks,
    openSourceDialog,
    openTaskComposer,
    openTaskEditor,
    refresh,
    removeSource,
    retryConnection,
    saveReschedule,
    saveSyncInterval,
    setDocumentFilter,
    setTaskFilter,
    syncAll,
    syncOne,
    taskAction,
    testNotify,
    toggleNotify,
    toggleSource,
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
