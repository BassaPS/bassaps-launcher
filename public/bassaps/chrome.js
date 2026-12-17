/* One framework-independent implementation for every BASSAPS website. */
import snapshot from './services.json' with { type: 'json' };
import chromeCSS from './chrome-style.js';
import stageCSS from './stage-style.js';
import backdropCSS from './backdrop-style.js';
const chromeSheet = new CSSStyleSheet();
chromeSheet.replaceSync(chromeCSS);
const stageSheet = new CSSStyleSheet();
stageSheet.replaceSync(stageCSS);
const backdropSheet = new CSSStyleSheet();
backdropSheet.replaceSync(backdropCSS);
const asset = name => new URL(name, import.meta.url).href;
const star = `<svg class="star" viewBox="0 0 32 32" aria-hidden="true"><use href="${asset('icons.svg')}#brand-star"/></svg>`;
const discordIcon = `<svg viewBox="0 0 24 24" fill="currentColor" aria-hidden="true"><path d="M20.317 4.37a19.79 19.79 0 0 0-4.885-1.515.074.074 0 0 0-.079.037c-.21.375-.444.864-.608 1.25a18.27 18.27 0 0 0-5.487 0 12.64 12.64 0 0 0-.617-1.25.077.077 0 0 0-.079-.037A19.736 19.736 0 0 0 3.677 4.37a.07.07 0 0 0-.032.027C.533 9.046-.32 13.58.099 18.057a.082.082 0 0 0 .031.057 19.9 19.9 0 0 0 5.993 3.03.078.078 0 0 0 .084-.028c.462-.63.874-1.295 1.226-1.994a.076.076 0 0 0-.041-.106 13.107 13.107 0 0 1-1.872-.892.077.077 0 0 1-.008-.128 10.2 10.2 0 0 0 .372-.292.074.074 0 0 1 .077-.01c3.928 1.793 8.18 1.793 12.062 0a.074.074 0 0 1 .078.01c.12.098.246.198.373.292a.077.077 0 0 1-.006.127 12.299 12.299 0 0 1-1.873.892.077.077 0 0 0-.041.107c.36.698.772 1.362 1.225 1.993a.076.076 0 0 0 .084.028 19.839 19.839 0 0 0 6.002-3.03.077.077 0 0 0 .032-.054c.5-5.177-.838-9.674-3.549-13.66a.061.061 0 0 0-.031-.028zM8.02 15.33c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.956-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.956 2.418-2.157 2.418zm7.975 0c-1.183 0-2.157-1.085-2.157-2.419 0-1.333.955-2.419 2.157-2.419 1.21 0 2.176 1.096 2.157 2.42 0 1.333-.946 2.418-2.157 2.418z"/></svg>`;
const discordUrl = snapshot.community?.discord || 'https://discord.gg/qzV75FbKe';
const logo = `<span>BASS<b>APS</b></span>${star}`;
const origins = Object.fromEntries(Object.entries(snapshot.services).map(([id, service]) => [id, new URL(service.url).origin]));
function transferAppearance(link) {
  const target = new URL(link.href);
  const preference = window.BassapsAppearance?.read();
  if (target.origin !== location.origin && Object.values(origins).includes(target.origin) && preference) {
    target.searchParams.set('bps-appearance', preference);
    link.href = target.href;
  }
}
function href(item, service) { return item.serviceId === service ? new URL(item.url).pathname : item.url; }
function active(item, service, pathname) {
  if (item.serviceId !== service) return false;
  if (service !== 'portal') return true;
  return item.id === 'news' ? pathname.startsWith('/news') : pathname === '/';
}
function navigation(service, pathname) {
  return snapshot.navigation.map(item => `<a href="${href(item, service)}" data-origin="${origins[item.serviceId]}"${active(item, service, pathname) ? ' aria-current="location"' : ''}>${item.label}</a>`).join('');
}
class BassapsHeader extends HTMLElement {
  static observedAttributes = ['service', 'path'];
  connectedCallback() {
    if (this.shadowRoot) return;
    const shadow = this.attachShadow({ mode: 'open' });
    shadow.adoptedStyleSheets = [chromeSheet];
    shadow.innerHTML = `<link rel="stylesheet" href="${asset('chrome.css')}"><header class="header"><div class="inner"><a class="logo" href="${snapshot.services.portal.url}" aria-label="BASSAPS ホーム">${logo}</a><nav class="navigation" aria-label="グローバルナビゲーション"></nav><div class="utilities"><a class="discord-link" href="${discordUrl}" target="_blank" rel="noopener noreferrer" aria-label="Discord サーバーに参加" title="Discord サーバーに参加">${discordIcon}</a><label class="theme-control"><svg viewBox="0 0 24 24" aria-hidden="true"><circle cx="12" cy="12" r="8" fill="none" stroke="currentColor" stroke-width="1.5"/><path d="M12 4a8 8 0 0 1 0 16Z" fill="currentColor"/></svg><select class="theme" aria-label="表示テーマ"><option value="system">システム</option><option value="light">ライト</option><option value="dark">ダーク</option></select></label><button class="menu-button" aria-label="メニューを開く" aria-expanded="false" aria-controls="mobile-menu"><svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" aria-hidden="true"><path d="M4 6h16M4 12h16M4 18h16"/></svg></button></div></div><div class="scroll-rail" aria-hidden="true"></div></header><div class="mobile" id="mobile-menu" hidden><nav aria-label="モバイルナビゲーション"></nav></div>`;
    this.controller = new AbortController();
    shadow.querySelector('link')?.remove();
    const { signal } = this.controller;
    const trigger = shadow.querySelector('.menu-button');
    const menu = shadow.querySelector('.mobile');
    this.closeMenu = focus => {
      menu.hidden = true;
      trigger.setAttribute('aria-expanded', 'false');
      trigger.setAttribute('aria-label', 'メニューを開く');
      if (focus) trigger.focus();
    };
    trigger.addEventListener('click', () => {
      const open = menu.hidden;
      menu.hidden = !open;
      trigger.setAttribute('aria-expanded', String(open));
      trigger.setAttribute('aria-label', open ? 'メニューを閉じる' : 'メニューを開く');
    }, { signal });
    this.addEventListener('keydown', event => {
      if (event.key === 'Escape' && !menu.hidden) { this.closeMenu(true); event.preventDefault(); }
    }, { signal });
    document.addEventListener('click', event => { if (!event.composedPath().includes(this)) this.closeMenu(false); }, { signal });
    this.addEventListener('focusout', event => {
      const next = event.relatedTarget;
      if (next && !this.contains(next) && !shadow.contains(next)) this.closeMenu(false);
    }, { signal });
    const wide = matchMedia('(min-width: 1200px)');
    wide.addEventListener('change', () => this.closeMenu(false), { signal });
    shadow.querySelector('.theme').addEventListener('change', event => window.BassapsAppearance?.apply(event.target.value, true), { signal });
    const reflect = () => { shadow.querySelector('.theme').value = window.BassapsAppearance?.read() || 'system'; };
    document.addEventListener('bassaps-theme-change', reflect, { signal });
    reflect();
    shadow.addEventListener('click', event => {
      const link = event.composedPath().find(node => node instanceof HTMLAnchorElement);
      if (!link) return;
      this.closeMenu(false);
      if (event.button !== 0 || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      const destination = new URL(link.href);
      transferAppearance(link);
      if (destination.origin === location.origin && this.onNavigate) {
        event.preventDefault();
        this.onNavigate(destination.pathname + destination.search + destination.hash);
      }
    }, { signal });
    this.update();
  }
  update() {
    if (!this.shadowRoot) return;
    const html = navigation(this.getAttribute('service'), this.getAttribute('path') || location.pathname);
    const desktopNav = this.shadowRoot.querySelector('.navigation');
    const mobileNav = this.shadowRoot.querySelector('.mobile nav');
    if (desktopNav) desktopNav.innerHTML = html;
    if (mobileNav) mobileNav.innerHTML = html + `<a href="${discordUrl}" target="_blank" rel="noopener noreferrer">Discord サーバー ↗</a>`;
    const home = this.shadowRoot.querySelector('.logo');
    home.href = this.getAttribute('service') === 'portal' ? '/' : snapshot.services.portal.url;
    this.closeMenu?.(false);
    ensureBackdrop(this.getAttribute('service') || 'portal', location.pathname || this.getAttribute('path') || '/');
  }
  attributeChangedCallback() { this.update(); }
  disconnectedCallback() { this.controller?.abort(); }
}
class BassapsFooter extends HTMLElement {
  connectedCallback() {
    if (this.shadowRoot) return;
    const shadow = this.attachShadow({ mode: 'open' });
    shadow.adoptedStyleSheets = [chromeSheet];
    shadow.innerHTML = `<link rel="stylesheet" href="${asset('chrome.css')}"><footer class="footer"><div class="inner footer-row"><span class="system">© ${new Date().getFullYear()} BASSAPS NETWORK</span><nav aria-label="フッターナビゲーション"><a href="https://bassaps.com/projects">Projects</a><a href="https://bassaps.com/about">About</a><a href="https://bassaps.com/privacy">Privacy</a><a href="${discordUrl}" target="_blank" rel="noopener noreferrer">Discord</a><a href="${asset('licenses.txt')}">Licenses</a><a href="mailto:support@bassaps.com">support@bassaps.com</a></nav><span class="system">DESIGNED FOR THE FUTURE</span></div><div class="inner footer-disclaimer">個人運営の非公式プロジェクト · 関連ゲームの公式運営とは無関係です。</div></footer>`;
    shadow.querySelector('link')?.remove();
    shadow.addEventListener('click', event => {
      const link = event.composedPath().find(node => node instanceof HTMLAnchorElement);
      if (link) transferAppearance(link);
    });
  }
}
let stageEnginePromise = null;
function loadStageEngine() {
  if (!stageEnginePromise) stageEnginePromise = import('./stage-engine.js');
  return stageEnginePromise;
}
function parseTelemetry(raw) {
  if (!raw) return null;
  try {
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed) ? parsed : null;
  } catch {
    return null;
  }
}
class BassapsStage extends HTMLElement {
  static observedAttributes = ['scene', 'status', 'focus-node', 'caption', 'telemetry', 'interactive'];
  connectedCallback() {
    if (!this.shadowRoot) {
      const shadow = this.attachShadow({ mode: 'open' });
      shadow.adoptedStyleSheets = [stageSheet];
      shadow.innerHTML = `<div class="stage" data-ready="false" data-interactive="true"><div class="fallback"><slot></slot></div><canvas class="canvas" aria-hidden="true"></canvas><div class="hud" aria-hidden="true"><span class="hud-pill"><span class="hud-dot"></span><span class="hud-code"></span></span><span class="hud-hint">DRAG / ORBIT</span></div></div>`;
    }
    this.controller = new AbortController();
    const { signal } = this.controller;
    this.motionMedia = matchMedia('(prefers-reduced-motion: reduce)');
    this.syncAttributes();
    const handleMotion = () => {
      if (this.motionMedia.matches) this.teardownEngine();
      else this.scheduleMount();
    };
    this.motionMedia.addEventListener('change', handleMotion, { signal });
    document.addEventListener('bassaps-stage-focus', event => {
      const detail = event.detail || {};
      if (detail.scene && detail.scene !== this.getAttribute('scene')) return;
      this.dynamicFocus = detail.node || '';
      this.pushState();
    }, { signal });
    document.addEventListener('bassaps-stage-status', event => {
      const detail = event.detail || {};
      if (detail.status) this.setAttribute('status', detail.status);
      if (Array.isArray(detail.telemetry)) this.dynamicTelemetry = detail.telemetry;
      this.pushState();
    }, { signal });
    if (!this.motionMedia.matches) this.scheduleMount();
  }
  syncAttributes() {
    const stage = this.shadowRoot?.querySelector('.stage');
    if (!stage) return;
    const status = this.getAttribute('status') || '';
    if (status) stage.dataset.status = status;
    else delete stage.dataset.status;
    const interactive = this.getAttribute('interactive') !== 'false';
    stage.dataset.interactive = String(interactive);
    const hud = this.shadowRoot.querySelector('.hud');
    const code = this.shadowRoot.querySelector('.hud-code');
    const caption = this.getAttribute('caption');
    if (caption === 'none') {
      hud.hidden = true;
    } else {
      hud.hidden = false;
      if (caption && !this.engine) code.textContent = caption;
      else if (!code.textContent) code.textContent = caption || 'FIG.01 / NETWORK';
    }
  }
  scheduleMount() {
    if (this.engine || this.loading || this.motionMedia?.matches) return;
    if (this.mountObserver) this.mountObserver.disconnect();
    this.mountObserver = new IntersectionObserver(entries => {
      if (entries[0]?.isIntersecting) {
        this.mountObserver?.disconnect();
        this.mountObserver = null;
        void this.bootEngine();
      }
    }, { rootMargin: '140px' });
    this.mountObserver.observe(this);
  }
  async bootEngine() {
    if (this.engine || this.loading || !this.isConnected || this.motionMedia?.matches) return;
    this.loading = true;
    try {
      const mod = await loadStageEngine();
      if (!this.isConnected || this.motionMedia?.matches) return;
      const stage = this.shadowRoot.querySelector('.stage');
      const canvas = this.shadowRoot.querySelector('.canvas');
      const code = this.shadowRoot.querySelector('.hud-code');
      const initialState = this.currentState();
      this.engine = mod.mountStage({
        canvas,
        container: stage,
        sceneName: this.getAttribute('scene') || 'portal-orbit',
        initialState,
        onHudChange: text => {
          if (this.getAttribute('caption') !== 'none' && text) code.textContent = text;
        },
        onReady: () => {
          stage.dataset.ready = 'true';
        },
        onFallback: () => {
          stage.dataset.ready = 'false';
        },
      });
    } catch {
      const stage = this.shadowRoot?.querySelector('.stage');
      if (stage) stage.dataset.ready = 'false';
    } finally {
      this.loading = false;
    }
  }
  currentState() {
    return {
      status: this.getAttribute('status') || 'unknown',
      focusNode: this.dynamicFocus ?? (this.getAttribute('focus-node') || ''),
      telemetry: this.dynamicTelemetry ?? parseTelemetry(this.getAttribute('telemetry')),
    };
  }
  pushState() {
    this.syncAttributes();
    this.engine?.updateState(this.currentState());
  }
  teardownEngine() {
    this.mountObserver?.disconnect();
    this.mountObserver = null;
    this.engine?.dispose();
    this.engine = null;
    const stage = this.shadowRoot?.querySelector('.stage');
    if (stage) stage.dataset.ready = 'false';
  }
  attributeChangedCallback() {
    if (!this.shadowRoot) return;
    this.dynamicFocus = undefined;
    this.pushState();
  }
  disconnectedCallback() {
    this.teardownEngine();
    this.controller?.abort();
  }
}
function backdropIntensity(service, pathname) {
  const clean = (pathname || '/').replace(/\/+$/, '') || '/';
  if (service === 'docs') return clean === '/' ? 0.9 : 0;
  if (service === 'register') return clean === '/' ? 0.68 : 0;
  if (service === 'status') return 0.95;
  if (service === 'download') return 0.92;
  return 1.0;
}
function ensureBackdrop(service, pathname) {
  if (typeof document === 'undefined' || !document.body) return;
  let el = document.querySelector('bassaps-backdrop');
  if (!el) {
    el = document.createElement('bassaps-backdrop');
    el.setAttribute('aria-hidden', 'true');
    el.setAttribute('service', service);
    el.setAttribute('path', pathname || location.pathname);
    document.body.prepend(el);
    return;
  }
  el.setAttribute('service', service);
  el.setAttribute('path', pathname || location.pathname);
}
class BassapsBackdrop extends HTMLElement {
  static observedAttributes = ['service', 'path', 'status'];
  connectedCallback() {
    if (!this.shadowRoot) {
      const shadow = this.attachShadow({ mode: 'open' });
      shadow.adoptedStyleSheets = [backdropSheet];
      shadow.innerHTML = `<div class="backdrop" data-ready="false"><canvas class="canvas" aria-hidden="true"></canvas></div>`;
    }
    this.controller = new AbortController();
    const { signal } = this.controller;
    this.motionMedia = matchMedia('(prefers-reduced-motion: reduce)');
    const syncMotion = () => {
      if (this.motionMedia.matches) this.teardown();
      else void this.sync();
    };
    this.motionMedia.addEventListener('change', syncMotion, { signal });
    document.addEventListener('bassaps-stage-status', event => {
      const status = event.detail?.status;
      if (status) {
        this.liveStatus = status;
        this.engine?.setStatus(status);
      }
    }, { signal });
    if (!this.motionMedia.matches) void this.sync();
  }
  async sync() {
    if (!this.isConnected || this.motionMedia?.matches) return;
    const service = this.getAttribute('service') || 'portal';
    const pathname = this.getAttribute('path') || location.pathname;
    const intensity = backdropIntensity(service, pathname);
    const wrap = this.shadowRoot?.querySelector('.backdrop');
    if (intensity <= 0.01) {
      if (wrap) wrap.dataset.dimmed = 'true';
      this.engine?.setIntensity(0);
      return;
    }
    if (wrap) delete wrap.dataset.dimmed;
    if (this.engine) {
      this.engine.setIntensity(intensity);
      return;
    }
    if (this.loading) return;
    this.loading = true;
    try {
      const mod = await loadStageEngine();
      if (!this.isConnected || this.motionMedia?.matches) return;
      const latestIntensity = backdropIntensity(this.getAttribute('service') || service, this.getAttribute('path') || location.pathname);
      if (latestIntensity <= 0.01) return;
      const canvas = this.shadowRoot.querySelector('.canvas');
      this.engine = mod.mountBackdrop({
        canvas,
        service,
        intensity: latestIntensity,
        onReady: () => {
          if (wrap) wrap.dataset.ready = 'true';
          document.documentElement.dataset.bpsBackdrop = 'ready';
        },
        onFallback: () => {
          if (wrap) wrap.dataset.ready = 'false';
        },
      });
      if (this.liveStatus) this.engine.setStatus(this.liveStatus);
    } catch {
      if (wrap) wrap.dataset.ready = 'false';
    } finally {
      this.loading = false;
    }
  }
  teardown() {
    this.engine?.dispose();
    this.engine = null;
    const wrap = this.shadowRoot?.querySelector('.backdrop');
    if (wrap) wrap.dataset.ready = 'false';
    delete document.documentElement.dataset.bpsBackdrop;
  }
  attributeChangedCallback() {
    if (this.shadowRoot) void this.sync();
  }
  disconnectedCallback() {
    this.teardown();
    this.controller?.abort();
  }
}
if (!customElements.get('bassaps-header')) customElements.define('bassaps-header', BassapsHeader);
if (!customElements.get('bassaps-footer')) customElements.define('bassaps-footer', BassapsFooter);
if (!customElements.get('bassaps-stage')) customElements.define('bassaps-stage', BassapsStage);
if (!customElements.get('bassaps-backdrop')) customElements.define('bassaps-backdrop', BassapsBackdrop);

/* Whole-page CSP-safe kinetic choreography: scroll rail, 3D card tilt/sheen, magnetic CTAs & scroll reveal. */
(() => {
  const reduced = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const revealAll = nodes => nodes.forEach(node => node.classList.add('bps-visible'));
  let observer = null;
  if (!reduced && 'IntersectionObserver' in window) {
    document.documentElement.dataset.bpsMotion = 'ready';
    observer = new IntersectionObserver(entries => {
      entries.forEach(entry => {
        if (entry.isIntersecting) {
          entry.target.classList.add('bps-visible');
          observer.unobserve(entry.target);
        }
      });
    }, { threshold: 0.05, rootMargin: '0px 0px -20px 0px' });
  }
  const scan = () => {
    const targets = document.querySelectorAll('[data-bps-reveal]:not(.bps-visible)');
    if (!targets.length) return;
    if (!observer) { revealAll(targets); return; }
    targets.forEach(el => observer.observe(el));
  };
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', scan, { once: true });
  else scan();
  new MutationObserver(scan).observe(document.documentElement, { childList: true, subtree: true });

  if (reduced) return;

  // Dynamic CSS custom properties via Constructable Stylesheet (strict style-src 'self' safe).
  const kineticSheet = new CSSStyleSheet();
  kineticSheet.replaceSync(`:root { --bps-scroll: 0; --bps-scroll-show: 0; --bps-tx: 0deg; --bps-ty: 0deg; --bps-px: 50%; --bps-py: 50%; --bps-mx: 0px; --bps-my: 0px; }`);
  document.adoptedStyleSheets = [...document.adoptedStyleSheets, kineticSheet];
  const rootStyle = kineticSheet.cssRules[0].style;

  let scrollScheduled = false;
  const syncScroll = () => {
    scrollScheduled = false;
    const y = window.scrollY || 0;
    const max = Math.max(1, document.documentElement.scrollHeight - window.innerHeight);
    const ratio = Math.min(1, Math.max(0, y / max));
    rootStyle.setProperty('--bps-scroll', ratio.toFixed(4));
    rootStyle.setProperty('--bps-scroll-show', y > 6 ? '1' : '0');
  };
  const onScroll = () => {
    if (!scrollScheduled) {
      scrollScheduled = true;
      requestAnimationFrame(syncScroll);
    }
  };
  window.addEventListener('scroll', onScroll, { passive: true });
  window.addEventListener('resize', onScroll, { passive: true });

  if (!matchMedia('(pointer: fine)').matches) return;

  const TILT_SELECTOR = '.showcase-item, .app-card, .news-row, .start-flow a, .docs-home-stage-card, .status-telemetry-grid > .panel, .release-strip';
  const MAG_SELECTOR = '.button.primary, .button.secondary, .btn-primary, .VPButton.brand, .VPButton.alt';
  let activeTilt = null;
  let activeMag = null;

  document.addEventListener('pointermove', event => {
    const target = event.target instanceof Element ? event.target : null;
    const card = target?.closest(TILT_SELECTOR) || null;
    if (card !== activeTilt) {
      activeTilt?.removeAttribute('data-bps-tilt');
      activeTilt = card;
      activeTilt?.setAttribute('data-bps-tilt', '');
    }
    if (activeTilt) {
      const r = activeTilt.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        const nx = (event.clientX - r.left) / r.width;
        const ny = (event.clientY - r.top) / r.height;
        const rx = (0.5 - ny) * 6.5;
        const ry = (nx - 0.5) * 7.5;
        rootStyle.setProperty('--bps-tx', `${rx.toFixed(2)}deg`);
        rootStyle.setProperty('--bps-ty', `${ry.toFixed(2)}deg`);
        rootStyle.setProperty('--bps-px', `${(nx * 100).toFixed(1)}%`);
        rootStyle.setProperty('--bps-py', `${(ny * 100).toFixed(1)}%`);
      }
    }

    const btn = target?.closest(MAG_SELECTOR) || null;
    if (btn !== activeMag) {
      activeMag?.removeAttribute('data-bps-mag');
      activeMag = btn;
      activeMag?.setAttribute('data-bps-mag', '');
    }
    if (activeMag) {
      const r = activeMag.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        const mx = ((event.clientX - r.left) / r.width - 0.5) * 9;
        const my = ((event.clientY - r.top) / r.height - 0.5) * 7;
        rootStyle.setProperty('--bps-mx', `${mx.toFixed(1)}px`);
        rootStyle.setProperty('--bps-my', `${my.toFixed(1)}px`);
      }
    }
  }, { passive: true });

  document.addEventListener('pointerleave', () => {
    activeTilt?.removeAttribute('data-bps-tilt');
    activeTilt = null;
    activeMag?.removeAttribute('data-bps-mag');
    activeMag = null;
  });
})();
