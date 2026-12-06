// Interactive Lumaform Landing Page Studio Preview & Agent Tabs

const WORKSPACES = {
  edit: {
    badge: 'Edit · NLE Timeline',
    title: 'Edit Workspace',
    desc: 'Premiere-style multi-track editing: instant drag-to-timeline, smart split (S), razor blade (C), ripple delete, speed ramps, and live audio mixing.',
    compare: false,
    overlay: 'title',
  },
  design: {
    badge: 'Design · Vector & Bezier',
    title: 'Design Workspace',
    desc: 'Illustrator-style Pen & Bezier Path editing, crisp vector shapes (rectangle, ellipse, polygon, star, arrows), dashed strokes, and alignment guides.',
    compare: false,
    overlay: 'vector',
  },
  animate: {
    badge: 'Animate · Cel & Onion Skin',
    title: 'Animate Workspace',
    desc: 'Frame-by-frame cel drawing directly on the canvas with Brush (B), Eraser (E), keyframe filmstrip (F6/F7), and cyan/emerald Onion Skinning.',
    compare: false,
    overlay: 'onion',
  },
  motion: {
    badge: 'Motion · Keyframes & Paths',
    title: 'Motion Workspace',
    desc: 'After Effects-style compositing with live motion paths, cubic easing curves, layer parenting, Null Objects, expressions, and 17 draggable transitions.',
    compare: false,
    overlay: 'motion',
  },
  text: {
    badge: 'Text · Kinetic Typography',
    title: 'Text Workspace',
    desc: 'Variable Inter & Playfair Display weights (100–900), 10 animated entrances & exits, lower thirds, and native SubRip (.srt) / WebVTT (.vtt) subtitle import.',
    compare: false,
    overlay: 'title',
  },
  color: {
    badge: 'Color · Live Grade & Compare',
    title: 'Color Workspace',
    desc: 'Drag the Exposure, Contrast, and Saturation sliders above—or scrub the Before/After wipe—to grade the live coastal frame in real time.',
    compare: true,
    overlay: 'none',
  },
  photo: {
    badge: 'Photo · Non-Destructive Stills',
    title: 'Photo Workspace',
    desc: 'Crop, rotate, color grade, apply 12 curated cinema looks or masks, compare before/after with one click, and export crisp PNG or JPEG stills.',
    compare: false,
    overlay: 'crop',
  },
};

const AGENTS = {
  claude: {
    file: '~/.claude.json',
    method: 'MCP Server (stdio)',
    snippet: `{
  <span class="k">"mcpServers"</span>: {
    <span class="k">"lumaform"</span>: {
      <span class="k">"command"</span>: <span class="s">"C:\\\\...\\\\lumaform-agent.exe"</span>,
      <span class="k">"args"</span>: [<span class="s">"mcp"</span>]
    }
  }
}`,
  },
  codex: {
    file: '~/.codex/config.toml',
    method: 'MCP Server (stdio)',
    snippet: `<span class="k">[mcp_servers.lumaform]</span>
<span class="k">command</span> = <span class="s">"C:\\\\...\\\\lumaform-agent.exe"</span>
<span class="k">args</span> = [<span class="s">"mcp"</span>]`,
  },
  antigravity: {
    file: '~/.gemini/config/mcp_config.json',
    method: 'MCP Server (stdio)',
    snippet: `{
  <span class="k">"mcpServers"</span>: {
    <span class="k">"lumaform"</span>: {
      <span class="k">"command"</span>: <span class="s">"C:\\\\...\\\\lumaform-agent.exe"</span>,
      <span class="k">"args"</span>: [<span class="s">"mcp"</span>]
    }
  }
}`,
  },
  cursor: {
    file: '~/.cursor/mcp.json',
    method: 'MCP Server (stdio)',
    snippet: `{
  <span class="k">"mcpServers"</span>: {
    <span class="k">"lumaform"</span>: {
      <span class="k">"command"</span>: <span class="s">"C:\\\\...\\\\lumaform-agent.exe"</span>,
      <span class="k">"args"</span>: [<span class="s">"mcp"</span>]
    }
  }
}`,
  },
  opencode: {
    file: '~/.config/opencode/opencode.json',
    method: 'MCP Server (local)',
    snippet: `{
  <span class="k">"mcp"</span>: {
    <span class="k">"lumaform"</span>: {
      <span class="k">"type"</span>: <span class="s">"local"</span>,
      <span class="k">"command"</span>: [<span class="s">"lumaform-agent"</span>, <span class="s">"mcp"</span>]
    }
  }
}`,
  },
  pi: {
    file: '~/.pi/agent/skills/lumaform/SKILL.md',
    method: 'CLI Skill',
    snippet: `<span class="c"># Direct CLI invocation (zero setup required)</span>
<span class="k">lumaform-agent</span> call add_media <span class="s">'{"file":"intro.mp4"}'</span>
<span class="k">lumaform-agent</span> call add_layer <span class="s">'{"kind":"text","preset":"main title","text":"NORTH COAST"}'</span>
<span class="k">lumaform-agent</span> call export    <span class="s">'{"output":"final.mp4"}'</span>`,
  },
};

document.addEventListener('DOMContentLoaded', () => {
  // Copy command button
  const copyBtn = document.getElementById('copy-cmd');
  if (copyBtn) {
    copyBtn.addEventListener('click', async () => {
      const cmd = copyBtn.dataset.cmd || '';
      try {
        await navigator.clipboard.writeText(cmd);
        copyBtn.textContent = 'Copied!';
        copyBtn.classList.add('copied');
        setTimeout(() => {
          copyBtn.textContent = 'Copy';
          copyBtn.classList.remove('copied');
        }, 1800);
      } catch (_) {
        copyBtn.textContent = 'Copied';
      }
    });
  }

  // Interactive Studio Workbench
  const wsTabs = document.querySelectorAll('.ws-tab');
  const monitorBadge = document.getElementById('monitor-badge');
  const wsNoteTitle = document.getElementById('ws-note-title');
  const wsNoteDesc = document.getElementById('ws-note-desc');
  const canvasFrame = document.getElementById('canvas-frame');
  const imgMain = document.getElementById('canvas-main');
  const imgBefore = document.getElementById('canvas-before');
  const compareHandle = document.getElementById('compare-handle');
  const overlays = {
    title: document.getElementById('overlay-title'),
    vector: document.getElementById('overlay-vector'),
    onion: document.getElementById('overlay-onion'),
    motion: document.getElementById('overlay-motion'),
    crop: document.getElementById('overlay-crop'),
  };

  const slExp = document.getElementById('sl-exp');
  const slCon = document.getElementById('sl-con');
  const slSat = document.getElementById('sl-sat');
  const slWipe = document.getElementById('sl-wipe');
  const valExp = document.getElementById('val-exp');
  const valCon = document.getElementById('val-con');
  const valSat = document.getElementById('val-sat');
  const valWipe = document.getElementById('val-wipe');
  const wipeRow = document.getElementById('wipe-row');

  const tlTracks = document.getElementById('tl-tracks');
  const playBtn = document.getElementById('play-btn');
  const tcNow = document.getElementById('tc-now');
  const vuL = document.getElementById('vu-l');
  const vuR = document.getElementById('vu-r');
  const assetCards = document.querySelectorAll('.asset-card[data-src]');

  let currentWorkspace = 'edit';
  let progress = 0.28; // 0..1 across 18.0s timeline
  let playing = false;
  let lastTick = performance.now();
  let customSrc = null;

  function applyGrade() {
    const exp = parseFloat(slExp.value);
    const con = parseFloat(slCon.value);
    const sat = parseFloat(slSat.value);
    const wipe = parseFloat(slWipe.value);
    valExp.textContent = `${exp >= 0 ? '+' : ''}${exp.toFixed(1)}`;
    valCon.textContent = `${Math.round(con)}%`;
    valSat.textContent = `${Math.round(sat)}%`;
    valWipe.textContent = `${Math.round(wipe)}%`;

    const brightness = Math.pow(2, exp * 0.45);
    imgMain.style.filter = `brightness(${brightness.toFixed(2)}) contrast(${con}%) saturate(${sat}%)`;
    imgBefore.style.clipPath = `inset(0 ${100 - wipe}% 0 0)`;
    compareHandle.style.left = `${wipe}%`;
  }

  function formatTimecode(sec) {
    const fps = 30;
    const totalFrames = Math.floor(sec * fps);
    const f = totalFrames % fps;
    const s = Math.floor(totalFrames / fps) % 60;
    const m = Math.floor(totalFrames / (fps * 60));
    const pad = (n) => String(n).padStart(2, '0');
    return `00:${pad(m)}:${pad(s)}:${pad(f)}`;
  }

  function updateTimelineVisuals() {
    const sec = progress * 18.0;
    tlTracks.style.setProperty('--ph', progress.toFixed(4));
    tcNow.textContent = formatTimecode(sec);

    const activeSrc = customSrc || (sec < 9.5 ? 'assets/coast.jpg' : 'assets/basalt.jpg');
    if (imgMain.getAttribute('src') !== activeSrc) {
      imgMain.setAttribute('src', activeSrc);
      imgBefore.setAttribute('src', activeSrc);
    }

    // Subtle title fade in/out across 1.2s..8.5s
    if (overlays.title) {
      const visible = currentWorkspace === 'text' || (currentWorkspace === 'edit' && sec >= 0.8 && sec <= 8.8);
      overlays.title.style.opacity = visible ? '1' : '0';
    }

    const energy = playing
      ? 35 + 48 * Math.abs(Math.sin(sec * 3.7))
      : 18 + 14 * Math.abs(Math.sin(sec * 2.1));
    vuL.style.width = `${Math.min(96, energy).toFixed(0)}%`;
    vuR.style.width = `${Math.min(96, energy * 0.92 + 4).toFixed(0)}%`;
  }

  function selectWorkspace(key) {
    const cfg = WORKSPACES[key];
    if (!cfg) return;
    currentWorkspace = key;
    wsTabs.forEach((btn) => btn.classList.toggle('active', btn.dataset.ws === key));
    monitorBadge.textContent = cfg.badge;
    wsNoteTitle.textContent = cfg.title;
    wsNoteDesc.textContent = cfg.desc;
    canvasFrame.classList.toggle('show-compare', cfg.compare);
    wipeRow.style.display = cfg.compare ? 'grid' : 'none';

    Object.entries(overlays).forEach(([name, el]) => {
      if (!el) return;
      if (name === 'title') {
        el.style.display = cfg.overlay === 'title' ? 'flex' : 'none';
      } else {
        el.style.display = cfg.overlay === name ? 'block' : 'none';
      }
    });
    if (key === 'color') {
      slExp.value = '0.3';
      slCon.value = '118';
      slSat.value = '128';
      applyGrade();
    }
    updateTimelineVisuals();
  }

  wsTabs.forEach((btn) => {
    btn.addEventListener('click', () => selectWorkspace(btn.dataset.ws));
  });

  [slExp, slCon, slSat, slWipe].forEach((el) => el.addEventListener('input', applyGrade));

  assetCards.forEach((card) => {
    card.addEventListener('click', () => {
      assetCards.forEach((c) => c.classList.remove('active'));
      card.classList.add('active');
      customSrc = card.dataset.src === 'auto' ? null : card.dataset.src;
      updateTimelineVisuals();
    });
  });

  // Timeline scrub interaction
  let scrubbing = false;
  function scrubFromEvent(e) {
    const rect = tlTracks.getBoundingClientRect();
    const railOffset = window.innerWidth <= 600 ? 70 : 96;
    const x = e.clientX - (rect.left + railOffset);
    const w = Math.max(1, rect.width - railOffset);
    progress = Math.max(0, Math.min(1, x / w));
    customSrc = null;
    updateTimelineVisuals();
  }

  tlTracks.addEventListener('pointerdown', (e) => {
    scrubbing = true;
    playing = false;
    playBtn.textContent = '▶';
    tlTracks.setPointerCapture(e.pointerId);
    scrubFromEvent(e);
  });
  tlTracks.addEventListener('pointermove', (e) => {
    if (scrubbing) scrubFromEvent(e);
  });
  tlTracks.addEventListener('pointerup', () => {
    scrubbing = false;
  });

  playBtn.addEventListener('click', () => {
    playing = !playing;
    customSrc = null;
    playBtn.textContent = playing ? '❚❚' : '▶';
    lastTick = performance.now();
  });

  document.getElementById('step-start').addEventListener('click', () => {
    playing = false;
    playBtn.textContent = '▶';
    progress = 0;
    customSrc = null;
    updateTimelineVisuals();
  });

  document.getElementById('step-end').addEventListener('click', () => {
    playing = false;
    playBtn.textContent = '▶';
    progress = 0.99;
    customSrc = null;
    updateTimelineVisuals();
  });

  function animate(now) {
    const dt = Math.min(0.1, (now - lastTick) / 1000);
    lastTick = now;
    if (playing) {
      progress += dt / 18.0;
      if (progress >= 1.0) progress = 0.0;
      updateTimelineVisuals();
    }
    requestAnimationFrame(animate);
  }
  requestAnimationFrame(animate);

  applyGrade();
  selectWorkspace('edit');

  // AI Agent Tabs
  const agentTabs = document.querySelectorAll('.agent-tab');
  const agentFile = document.getElementById('agent-file');
  const agentMethod = document.getElementById('agent-method');
  const agentCode = document.getElementById('agent-code');

  function selectAgent(key) {
    const info = AGENTS[key];
    if (!info) return;
    agentTabs.forEach((t) => t.classList.toggle('active', t.dataset.agent === key));
    agentFile.textContent = info.file;
    agentMethod.textContent = info.method;
    agentCode.innerHTML = info.snippet;
  }

  agentTabs.forEach((tab) => {
    tab.addEventListener('click', () => selectAgent(tab.dataset.agent));
  });
  selectAgent('claude');
});
