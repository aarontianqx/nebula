export function setupConfigManager({ fetchJson, element, t, date, applyTranslations }) {
  const $ = (id) => document.getElementById(id);
  const dialog = $("config-manager");
  const TABS = ["aliases", "routes", "policies", "json", "history"];
  let draft = null;
  let pristine = "";
  let activeVersion = null;
  let loadedVersion = null;
  let aliasProvider = null;
  let tab = "aliases";
  let busy = false;
  const expandedProviders = new Set();
  const expandedRoutes = new Set();

  const clone = (value) => JSON.parse(JSON.stringify(value));
  const cleanDraft = () => {
    const copy = clone(draft);
    for (const provider of Object.values(copy.providers || {})) delete provider.isNew;
    return copy;
  };
  const markDirty = () => {
    const dirty = draft && JSON.stringify(cleanDraft()) !== pristine;
    $("cfg-dirty").hidden = !dirty;
  };

  function feedback(message, isError = false) {
    const node = $("cfg-feedback");
    node.textContent = message || "";
    node.classList.toggle("cfg-error", Boolean(message && isError));
    node.classList.toggle("cfg-ok", Boolean(message && !isError));
  }

  function setBusy(value) {
    busy = value;
    for (const id of ["cfg-refresh", "cfg-add-provider", "cfg-add-route", "cfg-add-alias"])
      $(id).disabled = value;
    for (const id of ["cfg-validate", "cfg-publish"])
      $(id).disabled = value || !configEditEnabled;
  }

  function selectTab(next) {
    if (tab === "json" && next !== "json" && draft) {
      try {
        const parsed = JSON.parse($("cfg-json").value);
        if (!parsed || typeof parsed !== "object" || Array.isArray(parsed))
          throw new Error("object expected");
        draft = parsed;
        markDirty();
      } catch (error) {
        feedback(t("config.invalidJson", { message: error.message }), true);
        return;
      }
    }
    if (tab !== "json" && next === "json" && draft) {
      $("cfg-json").value = JSON.stringify(cleanDraft(), null, 2);
    }
    tab = next;
    for (const name of TABS) {
      $(`cfg-tab-${name}`).classList.toggle("selected", name === tab);
      $(`cfg-tab-${name}`).setAttribute("aria-selected", String(name === tab));
      $(`cfg-pane-${name}`).hidden = name !== tab;
    }
    if (tab === "aliases") renderAliases();
    if (tab === "routes") renderRoutes();
    if (tab === "policies") renderPolicies();
    if (tab === "history") loadHistory();
  }

  function field(labelText, input, hint = "") {
    const label = element("label", "cfg-field");
    label.append(element("span", "", labelText), input);
    if (hint) label.append(element("small", "cfg-field-hint", hint));
    return label;
  }

  function textInput(value, onChange, placeholder = "") {
    const input = element("input");
    input.type = "text";
    input.value = value ?? "";
    input.placeholder = placeholder;
    input.spellcheck = false;
    input.addEventListener("input", () => {
      onChange(input.value.trim());
      markDirty();
    });
    return input;
  }

  function numberInput(value, onChange, min = 1, max = 1073741824) {
    const input = element("input");
    input.type = "number";
    input.min = String(min);
    input.max = String(max);
    input.value = value ?? min;
    input.addEventListener("input", () => {
      onChange(Number(input.value));
      markDirty();
    });
    return input;
  }

  function checkbox(labelText, checked, onChange, hint = "") {
    const wrap = element("div", "cfg-check-item");
    const label = element("label", "cfg-check");
    const input = element("input");
    input.type = "checkbox";
    input.checked = Boolean(checked);
    input.addEventListener("change", () => {
      onChange(input.checked);
      markDirty();
    });
    label.append(input, element("span", "", labelText));
    wrap.append(label);
    if (hint) wrap.append(element("small", "cfg-field-hint", hint));
    return wrap;
  }

  function selectInput(value, options, onChange) {
    const select = element("select");
    for (const option of options) {
      const el = element("option", "", option.label);
      el.value = option.value;
      select.append(el);
    }
    select.value = value ?? "";
    select.addEventListener("change", () => {
      onChange(select.value);
      markDirty();
    });
    return select;
  }

  function removeButton(onClick) {
    const button = element("button", "cfg-remove", t("config.remove"));
    button.type = "button";
    button.addEventListener("click", () => {
      onClick();
      markDirty();
    });
    return button;
  }

  function ensureSections() {
    draft.providers ||= {};
    draft.routes ||= [];
    draft.admission = {
      strict: true,
      require_auth: true,
      expose_health: false,
      requests_per_second: 60,
      ...draft.admission,
    };
    draft.audit = { enabled: true, retention_days: 90, ...draft.audit };
    draft.capture = {
      enabled: false,
      providers: [],
      request_body: false,
      response_body: true,
      max_body_bytes: 8388608,
      max_total_bytes: 1073741824,
      retention_days: 3,
      ...draft.capture,
    };
    const names = Object.keys(draft.providers);
    if (!names.includes(draft.default_provider) && names.length)
      draft.default_provider = names[0];
    if (!names.includes(aliasProvider)) aliasProvider = draft.default_provider;
  }

  function renderSummary() {
    const providerNames = Object.keys(draft.providers);
    $("cfg-summary").replaceChildren(
      element("span", "cfg-version-pill", t("config.activeVersion", { version: activeVersion ?? "—" })),
      loadedVersion && loadedVersion !== activeVersion
        ? element("span", "cfg-inspect-pill", t("config.inspecting", { version: loadedVersion }))
        : "",
      field(
        t("config.defaultProvider"),
        selectInput(
          draft.default_provider,
          providerNames.map((name) => ({ value: name, label: name })),
          (value) => {
            draft.default_provider = value;
          },
        ),
      ),
    );
  }

  function renderAliases() {
    if (!draft) return;
    ensureSections();
    renderSummary();
    const providerNames = Object.keys(draft.providers);
    const switcher = $("cfg-alias-providers");
    switcher.replaceChildren();
    for (const name of providerNames) {
      const count = Object.keys(draft.providers[name].model_aliases || {}).length;
      const pill = element("button", `cfg-provider-pill ${name === aliasProvider ? "selected" : ""}`);
      pill.type = "button";
      pill.append(
        element("span", "", name),
        element("span", "cfg-count", String(count)),
      );
      pill.addEventListener("click", () => {
        aliasProvider = name;
        renderAliases();
      });
      switcher.append(pill);
    }

    const tbody = $("cfg-alias-rows");
    tbody.replaceChildren();
    if (!providerNames.length) {
      const row = tbody.insertRow();
      const cell = row.insertCell();
      cell.colSpan = 4;
      cell.className = "empty";
      cell.textContent = t("config.noProviders");
      return;
    }
    const provider = draft.providers[aliasProvider];
    provider.model_aliases ||= {};
    const query = $("cfg-alias-search").value.trim().toLowerCase();
    const entries = Object.entries(provider.model_aliases).filter(
      ([alias, target]) =>
        !query || alias.toLowerCase().includes(query) || target.toLowerCase().includes(query),
    );
    if (!entries.length) {
      const row = tbody.insertRow();
      const cell = row.insertCell();
      cell.colSpan = 4;
      cell.className = "empty";
      cell.textContent = query ? t("config.noMatch") : t("config.emptyAliases");
    }
    for (const [alias, target] of entries) {
      const row = tbody.insertRow();
      row.className = "cfg-alias-row";
      const aliasCell = row.insertCell();
      const arrowCell = row.insertCell();
      const targetCell = row.insertCell();
      const actionCell = row.insertCell();
      actionCell.className = "numeric";

      aliasCell.append(
        textInput(alias, (nextAlias) => {
          if (!nextAlias || nextAlias === alias || provider.model_aliases[nextAlias]) return;
          const updated = Object.fromEntries(
            Object.entries(provider.model_aliases).map(([k, v]) =>
              k === alias ? [nextAlias, v] : [k, v],
            ),
          );
          provider.model_aliases = updated;
        }, "kimi-fast"),
      );
      arrowCell.textContent = "→";
      arrowCell.className = "cfg-arrow";
      targetCell.append(
        textInput(target, (v) => {
          provider.model_aliases[alias] = v;
        }, "coding-model-1201"),
      );
      actionCell.append(
        removeButton(() => {
          delete provider.model_aliases[alias];
          renderAliases();
        }),
      );
    }
  }

  function renderRoutes() {
    if (!draft) return;
    ensureSections();
    const providerNames = Object.keys(draft.providers);

    const providersNode = $("cfg-providers");
    providersNode.replaceChildren();
    for (const [key, provider] of Object.entries(draft.providers)) {
      const open = expandedProviders.has(key);
      const card = element("section", `cfg-accordion-item ${open ? "open" : ""}`);
      const head = element("div", "cfg-accordion-head");
      const toggle = element("button", "cfg-accordion-toggle");
      toggle.type = "button";
      toggle.setAttribute("aria-expanded", String(open));
      toggle.append(
        element("span", "cfg-caret", open ? "▾" : "▸"),
        element("strong", "cfg-accordion-title", key),
        element("code", "cfg-accordion-sub", `${provider.origin}${provider.base_path || ""}`),
        element(
          "span",
          "cfg-badge",
          `${Object.keys(provider.model_aliases || {}).length} ${t("config.aliasUnit")} · ${Object.keys(provider.request_profiles || {}).length} ${t("config.profileUnit")}`,
        ),
      );
      toggle.addEventListener("click", () => {
        if (expandedProviders.has(key)) expandedProviders.delete(key);
        else expandedProviders.add(key);
        renderRoutes();
      });
      head.append(toggle, removeButton(() => {
        expandedProviders.delete(key);
        delete draft.providers[key];
        if (draft.default_provider === key)
          draft.default_provider = Object.keys(draft.providers)[0] || "";
        renderRoutes();
      }));
      card.append(head);
      if (open) {
        const body = element("div", "cfg-accordion-body");
        const grid = element("div", "cfg-grid");
        grid.append(
          field(
            t("config.providerName"),
            textInput(key, (nextName) => {
              if (!nextName || nextName === key || draft.providers[nextName]) return;
              draft.providers = Object.fromEntries(
                Object.entries(draft.providers).map(([k, v]) => (k === key ? [nextName, v] : [k, v])),
              );
              if (draft.default_provider === key) draft.default_provider = nextName;
              if (aliasProvider === key) aliasProvider = nextName;
              for (const route of draft.routes)
                if (route.provider === key) route.provider = nextName;
            }),
          ),
          field(t("config.origin"), textInput(provider.origin, (v) => (provider.origin = v), "https://api.example.com")),
          field(t("config.basePath"), textInput(provider.base_path, (v) => (provider.base_path = v), "/coding"), t("config.basePathHint")),
        );
        body.append(grid, renderProfilesEditor(provider));
        card.append(body);
      }
      providersNode.append(card);
    }

    const routesNode = $("cfg-routes");
    routesNode.replaceChildren();
    draft.routes.forEach((route, index) => {
      const open = expandedRoutes.has(index);
      const card = element("section", `cfg-accordion-item ${open ? "open" : ""}`);
      const head = element("div", "cfg-accordion-head");
      const toggle = element("button", "cfg-accordion-toggle");
      toggle.type = "button";
      toggle.setAttribute("aria-expanded", String(open));
      const match = route.path || `${route.path_prefix}/*`;
      const target = route.upstream_path || `${route.path_prefix || ""}${route.strip_prefix ? " (strip)" : ""}`;
      toggle.append(
        element("span", "cfg-caret", open ? "▾" : "▸"),
        element("strong", "cfg-accordion-title", route.id),
        element("code", "cfg-accordion-sub", `${route.method || "ANY"} ${match}`),
        element("span", "cfg-route-target", `→ ${route.provider || draft.default_provider} · ${target}`),
        route.adapter ? element("span", "cfg-badge accent", route.adapter) : "",
      );
      toggle.addEventListener("click", () => {
        if (expandedRoutes.has(index)) expandedRoutes.delete(index);
        else expandedRoutes.add(index);
        renderRoutes();
      });
      head.append(toggle, removeButton(() => {
        expandedRoutes.delete(index);
        draft.routes.splice(index, 1);
        renderRoutes();
      }));
      card.append(head);
      if (open) card.append(renderRouteBody(route, index, providerNames));
      routesNode.append(card);
    });
  }

  function renderProfilesEditor(provider) {
    const box = element("div", "cfg-sub");
    box.append(element("h5", "", t("config.requestProfiles")));
    const profiles = provider.request_profiles ||= {};
    for (const [name, profile] of Object.entries(profiles)) {
      const row = element("div", "cfg-profile-card");
      const head = element("div", "cfg-card-head");
      head.append(
        element("strong", "", name),
        removeButton(() => {
          delete profiles[name];
          renderRoutes();
        }),
      );
      const grid = element("div", "cfg-grid");
      grid.append(
        field(
          t("config.profileRemove"),
          textInput((profile.remove || []).join(", "), (v) => {
            profile.remove = v ? v.split(",").map((s) => s.trim()).filter(Boolean) : [];
          }, "temperature, reasoning_effort"),
        ),
        field(
          t("config.profileSet"),
          textInput(JSON.stringify(profile.set || {}), (v) => {
            try {
              profile.set = JSON.parse(v || "{}");
              feedback("");
            } catch (error) {
              feedback(t("config.invalidJson", { message: error.message }), true);
            }
          }, '{"thinking":{"type":"disabled"}}'),
        ),
      );
      row.append(head, grid);
      box.append(row);
    }
    const add = element("button", "cfg-small", t("config.addProfile"));
    add.type = "button";
    add.addEventListener("click", () => {
      let i = 1;
      while (profiles[`profile_${i}`]) i++;
      profiles[`profile_${i}`] = { set: {}, remove: [] };
      renderRoutes();
    });
    box.append(add);
    return box;
  }

  function renderRouteBody(route, index, providerNames) {
    const body = element("div", "cfg-accordion-body");
    const grid = element("div", "cfg-grid");
    const matchType = route.path ? "path" : "path_prefix";
    const matchValue = route.path ?? route.path_prefix ?? "/";
    grid.append(
      field(t("config.routeId"), textInput(route.id, (v) => (route.id = v))),
      field(
        t("config.method"),
        selectInput(
          route.method || "",
          [
            { value: "", label: t("config.anyMethod") },
            ...["GET", "POST", "PUT", "DELETE", "PATCH"].map((m) => ({ value: m, label: m })),
          ],
          (v) => (route.method = v || null),
        ),
      ),
      field(
        t("config.matchType"),
        selectInput(
          matchType,
          [
            { value: "path_prefix", label: t("config.prefix") },
            { value: "path", label: t("config.exactPath") },
          ],
          (v) => {
            if (v === "path") {
              route.path = matchValue;
              route.path_prefix = null;
              route.strip_prefix = false;
            } else {
              route.path_prefix = matchValue;
              route.path = null;
            }
            renderRoutes();
          },
        ),
      ),
      field(t("config.path"), textInput(matchValue, (v) => {
        if (matchType === "path") route.path = v;
        else route.path_prefix = v;
      })),
      field(
        t("config.provider"),
        selectInput(
          route.provider || "",
          [
            { value: "", label: t("config.defaultProviderFallback") },
            ...providerNames.map((name) => ({ value: name, label: name })),
          ],
          (v) => (route.provider = v || null),
        ),
      ),
      field(t("config.upstreamPath"), textInput(route.upstream_path, (v) => (route.upstream_path = v || null), "/v1/chat/completions")),
      field(
        t("config.adapter"),
        selectInput(
          route.adapter || "",
          [
            { value: "", label: t("config.rawPassthrough") },
            { value: "completions_to_chat", label: "completions_to_chat" },
          ],
          (v) => {
            route.adapter = v || null;
            if (v === "completions_to_chat") {
              route.method = "POST";
              route.prompt_mode ||= "fim_qwen";
              route.upstream_path ||= "/v1/chat/completions";
              route.max_request_bytes ||= 2097152;
              route.max_json_response_bytes ||= 8388608;
              route.max_sse_event_bytes ||= 1048576;
              route.unknown_fields ||= "reject";
            } else {
              route.prompt_mode = null;
            }
            renderRoutes();
          },
        ),
      ),
    );
    if (route.adapter === "completions_to_chat") {
      grid.append(
        field(
          t("config.promptMode"),
          selectInput(
            route.prompt_mode || "fim_qwen",
            [
              { value: "fim_qwen", label: "fim_qwen" },
              { value: "raw_user", label: "raw_user" },
            ],
            (v) => (route.prompt_mode = v),
          ),
        ),
        field(t("config.requestProfile"), textInput(route.request_profile, (v) => (route.request_profile = v || null))),
      );
    }
    body.append(grid);
    if (matchType === "path_prefix") {
      const inline = element("div", "cfg-inline");
      inline.append(checkbox(t("config.stripPrefix"), route.strip_prefix, (v) => (route.strip_prefix = v)));
      body.append(inline);
    }
    return body;
  }

  function renderPolicies() {
    if (!draft) return;
    ensureSections();
    renderSummary();
    const grid = $("cfg-toggles");
    const admission = element("section", "cfg-policy-card");
    admission.append(
      element("h3", "", t("config.admissionTitle")),
      checkbox(t("config.admissionStrict"), draft.admission.strict, (v) => (draft.admission.strict = v), t("config.admissionStrictHint")),
      checkbox(t("config.requireAuth"), draft.admission.require_auth, (v) => (draft.admission.require_auth = v), t("config.requireAuthHint")),
      field(t("config.rps"), numberInput(draft.admission.requests_per_second, (v) => (draft.admission.requests_per_second = v), 1, 100000), t("config.rpsHint")),
    );

    const audit = element("section", "cfg-policy-card");
    const limits = element("details", "cfg-advanced");
    limits.append(element("summary", "", t("config.advancedLimits")));
    const limitsGrid = element("div", "cfg-grid");
    limitsGrid.append(
      field("max_request_json_bytes", numberInput(draft.audit.max_request_json_bytes ?? 8388608, (v) => (draft.audit.max_request_json_bytes = v))),
      field("max_response_json_bytes", numberInput(draft.audit.max_response_json_bytes ?? 8388608, (v) => (draft.audit.max_response_json_bytes = v))),
      field("max_sse_event_bytes", numberInput(draft.audit.max_sse_event_bytes ?? 1048576, (v) => (draft.audit.max_sse_event_bytes = v))),
      field("max_decoded_response_bytes", numberInput(draft.audit.max_decoded_response_bytes ?? 67108864, (v) => (draft.audit.max_decoded_response_bytes = v))),
    );
    limits.append(limitsGrid);
    audit.append(
      element("h3", "", t("config.auditTitle")),
      checkbox(t("config.auditEnabled"), draft.audit.enabled, (v) => (draft.audit.enabled = v), t("config.auditEnabledHint")),
      field(t("config.retentionDays"), numberInput(draft.audit.retention_days, (v) => (draft.audit.retention_days = v), 1, 3650)),
      limits,
    );

    const capture = element("section", "cfg-policy-card");
    const providerChecks = element("div", "cfg-checks-inline");
    capture.append(
      element("h3", "", t("config.captureTitle")),
      checkbox(t("config.captureEnabled"), draft.capture.enabled, (v) => (draft.capture.enabled = v), t("config.captureEnabledHint")),
      checkbox(t("config.captureReqBody"), draft.capture.request_body, (v) => (draft.capture.request_body = v)),
      checkbox(t("config.captureRespBody"), draft.capture.response_body, (v) => (draft.capture.response_body = v)),
      field(t("config.captureRetentionDays"), numberInput(draft.capture.retention_days, (v) => (draft.capture.retention_days = v), 1, 3650)),
    );
    for (const name of Object.keys(draft.providers)) {
      providerChecks.append(
        checkbox(name, (draft.capture.providers || []).includes(name), (checked) => {
          const set = new Set(draft.capture.providers || []);
          if (checked) set.add(name);
          else set.delete(name);
          draft.capture.providers = [...set];
        }),
      );
    }
    capture.append(providerChecks);

    grid.replaceChildren(admission, audit, capture);
  }

  let configEditEnabled = true;

  async function loadConfig(version = null) {
    setBusy(true);
    try {
      const result = await fetchJson(
        version == null ? "api/config" : `api/config/versions/${version}`,
      );
      if (result.config_edit_enabled === false) {
        configEditEnabled = false;
        $("cfg-publish").disabled = true;
        $("cfg-validate").disabled = true;
        feedback(t("config.editDisabled"), true);
        return;
      }
      configEditEnabled = true;
      if (version == null) activeVersion = result.version;
      loadedVersion = result.version;
      draft = clone(result.config);
      pristine = JSON.stringify(cleanDraft());
      markDirty();
      expandedProviders.clear();
      expandedRoutes.clear();
      aliasProvider = draft.default_provider;
      if (tab === "aliases") renderAliases();
      if (tab === "routes") renderRoutes();
      if (tab === "policies") renderPolicies();
      if (tab === "json") $("cfg-json").value = JSON.stringify(cleanDraft(), null, 2);
      loadHistory();
      feedback("");
    } catch (error) {
      feedback(error.message || String(error), true);
    } finally {
      setBusy(false);
    }
  }

  async function loadHistory() {
    const target = $("cfg-history-list");
    target.replaceChildren(element("p", "empty", t("common.waiting")));
    try {
      const result = await fetchJson("api/config/versions");
      target.replaceChildren();
      for (const item of result.versions) {
        const row = element("div", "cfg-history-row");
        const info = element("div", "cfg-history-info");
        info.append(
          element("strong", "", `v${item.version}${item.version === activeVersion ? ` · ${t("config.current")}` : ""}`),
          element("span", "", `${date(item.created_at_ms, true)} · ${item.created_by} · ${item.provider_count} providers / ${item.route_count} routes`),
          item.note ? element("span", "cfg-note", item.note) : "",
        );
        const actions = element("div", "cfg-history-actions");
        const inspect = element("button", "cfg-small", t("config.inspect"));
        inspect.type = "button";
        inspect.addEventListener("click", () => loadConfig(item.version));
        actions.append(inspect);
        if (item.version !== activeVersion) {
          const rollback = element("button", "cfg-small", t("config.rollback"));
          rollback.type = "button";
          rollback.addEventListener("click", async () => {
            if (!window.confirm(t("config.rollbackConfirm", { version: item.version }))) return;
            setBusy(true);
            try {
              const saved = await fetchJson("api/config/rollback", {
                method: "POST",
                headers: { "content-type": "application/json" },
                body: JSON.stringify({ version: item.version, note: $("cfg-note").value.trim() }),
              });
              activeVersion = saved.version;
              await loadConfig();
              feedback(t("config.published", { version: saved.version }));
            } catch (error) {
              feedback(error.message || String(error), true);
            } finally {
              setBusy(false);
            }
          });
          actions.append(rollback);
        }
        row.append(info, actions);
        target.append(row);
      }
    } catch (error) {
      target.replaceChildren(element("p", "empty", error.message || String(error)));
    }
  }

  function collectDraft() {
    if (tab === "json") {
      draft = JSON.parse($("cfg-json").value);
      pristine = pristine;
      markDirty();
    }
    return cleanDraft();
  }

  $("cfg-add-alias").addEventListener("click", () => {
    if (!draft || busy) return;
    if (!aliasProvider || !draft.providers[aliasProvider]) return;
    const aliases = draft.providers[aliasProvider].model_aliases ||= {};
    let index = 1;
    while (aliases[`alias-${index}`]) index++;
    aliases[`alias-${index}`] = "";
    renderAliases();
    markDirty();
    const rows = $("cfg-alias-rows").querySelectorAll("input");
    rows[rows.length - 2]?.focus();
    rows[rows.length - 2]?.select();
  });

  $("cfg-alias-search").addEventListener("input", () => {
    if (draft && tab === "aliases") renderAliases();
  });

  $("cfg-add-provider").addEventListener("click", () => {
    if (!draft || busy) return;
    const name = `provider-${Date.now().toString(36)}`;
    draft.providers[name] = {
      origin: "https://api.example.com",
      base_path: "",
      model_aliases: {},
      request_profiles: {},
    };
    if (!draft.default_provider) draft.default_provider = name;
    expandedProviders.add(name);
    renderRoutes();
    markDirty();
  });

  $("cfg-add-route").addEventListener("click", () => {
    if (!draft || busy) return;
    draft.routes.push({
      id: `route-${draft.routes.length + 1}`,
      method: null,
      path: null,
      path_prefix: `/${draft.default_provider || "provider"}`,
      strip_prefix: true,
      provider: draft.default_provider || null,
      upstream_path: null,
      adapter: null,
      prompt_mode: null,
      request_profile: null,
      protocol: null,
      upstream_protocol: null,
      unknown_fields: "reject",
      max_request_bytes: 2097152,
      max_json_response_bytes: 8388608,
      max_sse_event_bytes: 1048576,
    });
    expandedRoutes.add(draft.routes.length - 1);
    renderRoutes();
    markDirty();
  });

  for (const name of TABS) {
    $(`cfg-tab-${name}`).addEventListener("click", () => selectTab(name));
  }

  $("cfg-validate").addEventListener("click", async () => {
    if (!draft || busy) return;
    setBusy(true);
    try {
      const config = collectDraft();
      const result = await fetchJson("api/config/validate", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ config, note: "" }),
      });
      feedback(
        t("config.validSummary", {
          providers: result.providers,
          routes: result.routes,
          defaultProvider: result.default_provider,
        }),
      );
    } catch (error) {
      feedback(error.serverMessage || error.message || String(error), true);
    } finally {
      setBusy(false);
    }
  });

  $("cfg-publish").addEventListener("click", async () => {
    if (!draft || busy) return;
    setBusy(true);
    try {
      const config = collectDraft();
      const result = await fetchJson("api/config", {
        method: "POST",
        headers: { "content-type": "application/json" },
        body: JSON.stringify({ config, note: $("cfg-note").value.trim() }),
      });
      activeVersion = result.version;
      loadedVersion = result.version;
      draft = clone(result.config);
      pristine = JSON.stringify(cleanDraft());
      markDirty();
      $("cfg-note").value = "";
      if (tab === "aliases") renderAliases();
      if (tab === "routes") renderRoutes();
      if (tab === "policies") renderPolicies();
      loadHistory();
      feedback(t("config.published", { version: result.version }));
    } catch (error) {
      feedback(error.serverMessage || error.message || String(error), true);
    } finally {
      setBusy(false);
    }
  });

  $("cfg-refresh").addEventListener("click", () => loadConfig());
  $("open-config-manager").addEventListener("click", () => {
    if (!dialog.open) dialog.showModal();
    selectTab("aliases");
    loadConfig();
  });
  $("close-config-manager").addEventListener("click", () => dialog.close());
  window.addEventListener("transit:languagechange", () => {
    applyTranslations(dialog);
    if (!draft) return;
    if (tab === "aliases") renderAliases();
    if (tab === "routes") renderRoutes();
    if (tab === "policies") renderPolicies();
  });
}
