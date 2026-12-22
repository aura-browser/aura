/* Aura — Vintage 1999 landing page interactions.
   Vanilla JS, no dependencies, no network calls. */
(function () {
  "use strict";

  var $ = function (selector, root) {
    return (root || document).querySelector(selector);
  };
  var $$ = function (selector, root) {
    return Array.prototype.slice.call((root || document).querySelectorAll(selector));
  };

  var baseTitle = document.title;

  /* ---------------------------------------------------------------------
     Toast
     --------------------------------------------------------------------- */
  var toastEl = $("#toast");
  var toastTimer = 0;

  function showToast(message, duration) {
    if (!toastEl) return;
    window.clearTimeout(toastTimer);
    toastEl.textContent = message;
    toastEl.hidden = false;
    toastTimer = window.setTimeout(
      function () {
        toastEl.hidden = true;
      },
      duration || 2400
    );
  }

  /* ---------------------------------------------------------------------
     Header: mobile navigation, scrolled state, active section link
     --------------------------------------------------------------------- */
  var header = $("#site-header");
  var navToggle = $("#nav-toggle");
  var nav = $("#site-nav");

  var navToggleLabel = navToggle ? navToggle.querySelector(".visually-hidden") : null;

  function setNavLabel(open) {
    if (navToggleLabel) navToggleLabel.textContent = open ? "关闭导航" : "打开导航";
  }

  function closeNav() {
    if (!header || !header.classList.contains("nav-open")) return;
    header.classList.remove("nav-open");
    if (navToggle) navToggle.setAttribute("aria-expanded", "false");
    setNavLabel(false);
  }

  if (header && navToggle && nav) {
    navToggle.addEventListener("click", function () {
      var open = !header.classList.contains("nav-open");
      header.classList.toggle("nav-open", open);
      navToggle.setAttribute("aria-expanded", String(open));
      setNavLabel(open);
    });

    nav.addEventListener("click", function (event) {
      if (event.target.closest("a")) closeNav();
    });

    document.addEventListener("click", function (event) {
      if (header.classList.contains("nav-open") && !header.contains(event.target)) {
        closeNav();
      }
    });

    document.addEventListener("keydown", function (event) {
      if (event.key === "Escape" && header.classList.contains("nav-open")) {
        closeNav();
        navToggle.focus();
      }
    });

    var desktopQuery = window.matchMedia("(min-width: 981px)");
    var handleViewportChange = function (event) {
      if (event.matches) closeNav();
    };
    if (typeof desktopQuery.addEventListener === "function") {
      desktopQuery.addEventListener("change", handleViewportChange);
    } else if (typeof desktopQuery.addListener === "function") {
      desktopQuery.addListener(handleViewportChange);
    }
  }

  var navLinks = $$(".site-nav > a:not(.btn)").filter(function (link) {
    var href = link.getAttribute("href") || "";
    return href.length > 1 && href.charAt(0) === "#";
  });
  var navSections = [];
  navLinks.forEach(function (link) {
    var section = document.getElementById(link.getAttribute("href").slice(1));
    if (section && navSections.indexOf(section) === -1) navSections.push(section);
  });

  navSections.sort(function (a, b) {
    return a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING ? -1 : 1;
  });

  var scrollTicking = false;

  function updateOnScroll() {
    scrollTicking = false;
    if (header) {
      header.classList.toggle("is-scrolled", window.scrollY > 12);
    }

    var offset = (header ? header.offsetHeight : 68) + 140;
    var currentId = "";
    for (var i = 0; i < navSections.length; i += 1) {
      if (navSections[i].getBoundingClientRect().top <= offset) {
        currentId = navSections[i].id;
      }
    }
    navLinks.forEach(function (link) {
      var isCurrent = link.getAttribute("href") === "#" + currentId;
      link.classList.toggle("is-current", isCurrent);
      if (isCurrent) {
        link.setAttribute("aria-current", "location");
      } else {
        link.removeAttribute("aria-current");
      }
    });
  }

  function requestScrollUpdate() {
    if (scrollTicking) return;
    scrollTicking = true;
    window.requestAnimationFrame(updateOnScroll);
  }

  window.addEventListener("scroll", requestScrollUpdate, { passive: true });
  window.addEventListener("resize", requestScrollUpdate);
  updateOnScroll();

  /* ---------------------------------------------------------------------
     Copy-to-clipboard with HTTP fallback (site is served over plain HTTP)
     --------------------------------------------------------------------- */
  function copyToClipboard(text) {
    if (navigator.clipboard && window.isSecureContext) {
      return navigator.clipboard.writeText(text).then(
        function () {
          return true;
        },
        function () {
          return legacyCopy(text);
        }
      );
    }
    return Promise.resolve(legacyCopy(text));
  }

  function legacyCopy(text) {
    var previousFocus = document.activeElement;
    var selection = null;
    var savedRange = null;
    var textarea = null;
    try {
      textarea = document.createElement("textarea");
      textarea.value = text;
      textarea.className = "clipboard-proxy";
      textarea.setAttribute("readonly", "");
      textarea.setAttribute("aria-hidden", "true");
      document.body.appendChild(textarea);

      selection = window.getSelection();
      if (selection && selection.rangeCount > 0) {
        savedRange = selection.getRangeAt(0).cloneRange();
      }

      textarea.focus({ preventScroll: true });
      textarea.select();
      textarea.setSelectionRange(0, textarea.value.length);
      return !!document.execCommand("copy");
    } catch (error) {
      return false;
    } finally {
      if (textarea && textarea.parentNode) {
        textarea.parentNode.removeChild(textarea);
      }
      if (selection) {
        try {
          selection.removeAllRanges();
          if (savedRange) selection.addRange(savedRange);
        } catch (error) {
          /* Selection restoration is best effort. */
        }
      }
      if (previousFocus && typeof previousFocus.focus === "function") {
        try {
          previousFocus.focus({ preventScroll: true });
        } catch (error) {
          /* Ignore focus restoration errors. */
        }
      }
    }
  }

  $$(".copy-btn").forEach(function (button) {
    var initialLabel = button.textContent;
    var resetTimer = 0;

    button.addEventListener("click", function () {
      var target = document.getElementById(button.getAttribute("data-copy-target") || "");
      if (!target) return;
      var text = (target.textContent || "").trim();
      if (!text) return;

      copyToClipboard(text).then(function (ok) {
        window.clearTimeout(resetTimer);
        button.textContent = ok ? "已复制 ✓" : "请手动复制";
        if (ok) {
          showToast("SHA-256 校验值已复制到剪贴板。");
        } else {
          showToast("自动复制失败，已选中校验值，请按 Ctrl/⌘ + C 复制。", 3600);
          try {
            var range = document.createRange();
            range.selectNodeContents(target);
            var selection = window.getSelection();
            if (selection) {
              selection.removeAllRanges();
              selection.addRange(range);
            }
          } catch (error) {
            /* Manual selection remains available. */
          }
        }
        resetTimer = window.setTimeout(function () {
          button.textContent = initialLabel;
        }, 1800);
      });
    });
  });

  /* ---------------------------------------------------------------------
     Design language preview
     --------------------------------------------------------------------- */
  var previewShell = $("#preview-shell");
  var benchNote = $("#bench-note");
  var styleButtons = $$(".seg-btn");
  var styleOrder = ["vintage", "material", "glass"];
  var styleNames = {
    vintage: "Vintage 1999",
    material: "Material 3",
    glass: "Liquid Glass"
  };
  var styleNotes = {
    vintage:
      "Vintage 1999（默认）：羊皮纸、墨绿、朱砂与黄铜；Cormorant Garamond 与 Cinzel 排版，纸纤维、星盘水印、双线框与四角菱形。",
    material:
      "Material 3 · 和風 Sakura：粉雾色调表面、胶囊控件与柔和层级；可再搭配四套地域调色板（Sakura / Classic / 新中式 / British）。",
    glass:
      "Liquid Glass · 雨夜：半透明玻璃面板、高光边缘与柔和光晕；背景与控件随光线折射，层次轻盈但保持清晰对比。"
  };

  styleButtons.forEach(function (button) {
    button.addEventListener("click", function () {
      var style = button.getAttribute("data-style");
      if (styleOrder.indexOf(style) === -1) return;

      styleButtons.forEach(function (item) {
        var active = item === button;
        item.classList.toggle("is-active", active);
        item.setAttribute("aria-pressed", String(active));
      });

      if (previewShell) {
        previewShell.classList.remove("style-vintage", "style-material", "style-glass");
        previewShell.classList.add("style-" + style);
        previewShell.setAttribute("aria-label", "Aura 界面预览（当前：" + styleNames[style] + "）");
      }
      if (benchNote && styleNotes[style]) {
        benchNote.textContent = styleNotes[style];
      }
    });
  });

  /* ---------------------------------------------------------------------
     Focus ritual (web preview of aura://focus)
     --------------------------------------------------------------------- */
  var focusToggle = $("#focus-toggle");
  var focusReset = $("#focus-reset");
  var focusTime = $("#focus-time");
  var focusProgress = $("#focus-progress");
  var focusMode = $("#focus-mode");
  var focusStatus = $("#focus-status");
  var focusBadge = $("#focus-badge");
  var modeButtons = $$(".mode-btn");

  if (
    focusToggle &&
    focusReset &&
    focusTime &&
    focusProgress &&
    focusMode &&
    focusStatus &&
    modeButtons.length
  ) {
    var MODES = {
      focus: {
        title: "Focus block · 25 minutes",
        badge: "DEEP WORK",
        ready: "Ready for a 25-minute focus block.",
        running: "Focus in progress — one thing at a time.",
        paused: "Paused — resume when you are ready.",
        done: "Focus block complete. Take a breath."
      },
      short: {
        title: "Short break · 5 minutes",
        badge: "SHORT BREAK",
        ready: "Ready for a 5-minute short break.",
        running: "Short break in progress — step away from the screen.",
        paused: "Break paused — resume when you are ready.",
        done: "Short break complete. Ready when you are."
      },
      long: {
        title: "Long break · 15 minutes",
        badge: "LONG BREAK",
        ready: "Ready for a 15-minute long break.",
        running: "Long break in progress — stretch and reset.",
        paused: "Long break paused — resume when you are ready.",
        done: "Long break complete. Ready when you are."
      }
    };

    var currentMode = "focus";
    var totalMs = 1500 * 1000;
    var remainingMs = totalMs;
    var isRunning = false;
    var endAt = 0;
    var intervalId = 0;

    var stopTimer = function () {
      if (intervalId) {
        window.clearInterval(intervalId);
        intervalId = 0;
      }
    };

    var formatTime = function (ms) {
      var totalSeconds = Math.max(0, Math.ceil(ms / 1000));
      var minutes = Math.floor(totalSeconds / 60);
      var seconds = totalSeconds % 60;
      return String(minutes).padStart(2, "0") + ":" + String(seconds).padStart(2, "0");
    };

    var renderTimer = function () {
      var config = MODES[currentMode];
      var elapsed = Math.min(totalMs, Math.max(0, totalMs - remainingMs));
      var percent = totalMs > 0 ? (elapsed / totalMs) * 100 : 0;
      var formatted = formatTime(remainingMs);

      focusTime.textContent = formatted;
      focusProgress.value = percent;
      focusProgress.setAttribute("aria-valuetext", Math.round(percent) + "% complete");

      if (remainingMs <= 0) {
        focusStatus.textContent = config.done;
      } else if (isRunning) {
        focusStatus.textContent = config.running;
      } else if (remainingMs < totalMs) {
        focusStatus.textContent = config.paused;
      } else {
        focusStatus.textContent = config.ready;
      }

      if (focusBadge) {
        focusBadge.textContent = remainingMs <= 0 ? "COMPLETE" : config.badge;
      }

      if (isRunning) {
        focusToggle.textContent = "❚❚ 暂停";
      } else if (remainingMs <= 0) {
        focusToggle.textContent = "↻ 再来一次";
      } else if (remainingMs < totalMs) {
        focusToggle.textContent = "▶ 继续";
      } else {
        focusToggle.textContent = "▶ 开始";
      }

      document.title = isRunning ? formatted + " · " + config.badge + " — Aura" : baseTitle;
    };

    var tick = function () {
      if (!isRunning) return;
      remainingMs = Math.max(0, endAt - Date.now());
      if (remainingMs <= 0) {
        remainingMs = 0;
        isRunning = false;
        stopTimer();
      }
      renderTimer();
    };

    var startTimer = function () {
      if (isRunning) return;
      if (remainingMs <= 0) remainingMs = totalMs;
      isRunning = true;
      endAt = Date.now() + remainingMs;
      stopTimer();
      intervalId = window.setInterval(tick, 250);
      renderTimer();
    };

    var pauseTimer = function () {
      if (!isRunning) return;
      remainingMs = Math.max(0, endAt - Date.now());
      isRunning = false;
      stopTimer();
      renderTimer();
    };

    var resetTimer = function () {
      isRunning = false;
      stopTimer();
      remainingMs = totalMs;
      renderTimer();
    };

    modeButtons.forEach(function (button) {
      button.setAttribute("aria-pressed", String(button.classList.contains("is-active")));
      button.addEventListener("click", function () {
        var nextMode = button.getAttribute("data-label");
        var seconds = Number(button.getAttribute("data-seconds"));
        if (!MODES[nextMode] || !Number.isFinite(seconds) || seconds <= 0) return;

        currentMode = nextMode;
        totalMs = seconds * 1000;
        isRunning = false;
        stopTimer();
        remainingMs = totalMs;

        modeButtons.forEach(function (item) {
          var active = item === button;
          item.classList.toggle("is-active", active);
          item.setAttribute("aria-pressed", String(active));
        });

        focusMode.textContent = MODES[currentMode].title;
        renderTimer();
      });
    });

    focusToggle.addEventListener("click", function () {
      if (isRunning) {
        pauseTimer();
      } else {
        startTimer();
      }
    });

    focusReset.addEventListener("click", resetTimer);

    document.addEventListener("visibilitychange", function () {
      if (!document.hidden && isRunning) tick();
    });

    window.addEventListener("pagehide", stopTimer);
    renderTimer();
  }

  /* ---------------------------------------------------------------------
     Gallery filters
     --------------------------------------------------------------------- */
  var filterButtons = $$(".filter-btn");
  var shots = $$(".gallery-grid .shot");
  var galleryCount = $("#gallery-count");

  if (filterButtons.length && shots.length) {
    filterButtons.forEach(function (button) {
      button.addEventListener("click", function () {
        var filter = button.getAttribute("data-filter") || "all";
        filterButtons.forEach(function (item) {
          var active = item === button;
          item.classList.toggle("is-active", active);
          item.setAttribute("aria-pressed", String(active));
        });

        var visibleCount = 0;
        shots.forEach(function (shot) {
          var show = filter === "all" || shot.getAttribute("data-cat") === filter;
          shot.hidden = !show;
          if (show) visibleCount += 1;
        });

        if (galleryCount) galleryCount.textContent = visibleCount + " 张图版";
      });
    });
  }

  /* ---------------------------------------------------------------------
     Lightbox with keyboard navigation and focus trap
     --------------------------------------------------------------------- */
  var lightbox = $("#lightbox");

  if (lightbox) {
    var lightboxImg = $("#lightbox-img");
    var lightboxCaption = $("#lightbox-caption");
    var lightboxCount = $("#lightbox-count");
    var lightboxPrev = $("#lightbox-prev");
    var lightboxNext = $("#lightbox-next");
    var lightboxPanel = $(".lightbox-panel", lightbox);
    var lightboxClose = $(".lightbox-close", lightbox);

    var lightboxItems = [];
    var lightboxIndex = 0;
    var lightboxOpen = false;
    var lastFocused = null;
    var backgroundRegions = [$("#site-header"), $("main"), $(".site-footer")].filter(Boolean);

    var setBackgroundInert = function (inert) {
      backgroundRegions.forEach(function (region) {
        region.inert = inert;
      });
    };

    var itemFromTrigger = function (trigger) {
      var img = trigger.querySelector("img");
      var fallbackAlt = img ? img.getAttribute("alt") || "" : "";
      return {
        src: trigger.getAttribute("data-full") || trigger.getAttribute("href") || "",
        caption: trigger.getAttribute("data-caption") || fallbackAlt,
        alt: fallbackAlt || trigger.getAttribute("data-caption") || "Aura screenshot"
      };
    };

    var renderLightbox = function () {
      if (!lightboxItems.length) return;
      lightboxIndex = (lightboxIndex + lightboxItems.length) % lightboxItems.length;
      var item = lightboxItems[lightboxIndex];
      lightboxImg.src = item.src;
      lightboxImg.alt = item.alt;
      lightboxCaption.textContent = item.caption;
      var single = lightboxItems.length < 2;
      lightboxPrev.hidden = single;
      lightboxNext.hidden = single;
      lightboxCount.hidden = single;
      lightboxCount.textContent = single ? "" : lightboxIndex + 1 + " / " + lightboxItems.length;
    };

    var openLightbox = function (items, startIndex) {
      if (!items || !items.length) return;
      lightboxItems = items;
      lightboxIndex = startIndex || 0;
      lastFocused = document.activeElement;
      lightboxOpen = true;
      lightbox.hidden = false;
      document.body.classList.add("modal-open");
      setBackgroundInert(true);
      renderLightbox();
      if (lightboxClose) lightboxClose.focus();
    };

    var closeLightbox = function () {
      if (!lightboxOpen) return;
      lightboxOpen = false;
      lightbox.hidden = true;
      document.body.classList.remove("modal-open");
      setBackgroundInert(false);
      lightboxImg.removeAttribute("src");
      lightboxCaption.textContent = "";
      lightboxCount.textContent = "";
      if (lastFocused && typeof lastFocused.focus === "function") {
        lastFocused.focus({ preventScroll: true });
      }
      lastFocused = null;
    };

    var stepLightbox = function (delta) {
      if (lightboxItems.length < 2) return;
      lightboxIndex += delta;
      renderLightbox();
    };

    $$("[data-lightbox]").forEach(function (trigger) {
      trigger.addEventListener("click", function (event) {
        var shot = trigger.closest(".shot");
        if (shot) {
          var visibleButtons = $$(".gallery-grid .shot:not([hidden]) .shot-btn");
          var start = visibleButtons.indexOf(trigger);
          if (start !== -1) {
            event.preventDefault();
            openLightbox(
              visibleButtons.map(itemFromTrigger),
              start
            );
            return;
          }
        }
        if (trigger.getAttribute("data-full")) {
          event.preventDefault();
          openLightbox([itemFromTrigger(trigger)], 0);
        }
      });
    });

    if (lightboxPrev) {
      lightboxPrev.addEventListener("click", function () {
        stepLightbox(-1);
      });
    }
    if (lightboxNext) {
      lightboxNext.addEventListener("click", function () {
        stepLightbox(1);
      });
    }
    $$("[data-lightbox-close]", lightbox).forEach(function (button) {
      button.addEventListener("click", closeLightbox);
    });

    document.addEventListener("keydown", function (event) {
      if (!lightboxOpen) return;

      if (event.key === "Escape") {
        event.preventDefault();
        closeLightbox();
        return;
      }
      if (event.key === "ArrowLeft") {
        event.preventDefault();
        stepLightbox(-1);
        return;
      }
      if (event.key === "ArrowRight") {
        event.preventDefault();
        stepLightbox(1);
        return;
      }
      if (event.key === "Tab" && lightboxPanel) {
        var focusable = $$("button", lightboxPanel).filter(function (element) {
          return !element.hidden && !element.disabled;
        });
        if (!focusable.length) {
          event.preventDefault();
          return;
        }
        var first = focusable[0];
        var last = focusable[focusable.length - 1];
        var active = document.activeElement;
        if (!lightboxPanel.contains(active)) {
          event.preventDefault();
          first.focus();
        } else if (event.shiftKey && active === first) {
          event.preventDefault();
          last.focus();
        } else if (!event.shiftKey && active === last) {
          event.preventDefault();
          first.focus();
        }
      }
    });
  }
})();
