
      try { document.documentElement.lang = localStorage.getItem('recall-lang') === 'en' ? 'en' : 'tr'; } catch (_) {}
    
      (() => {
        const root = document.documentElement;
        const languageButtons = document.querySelectorAll('[data-language]');
        function setLanguage(language) {
          const lang = language === 'en' ? 'en' : 'tr';
          root.lang = lang;
          languageButtons.forEach(button => button.setAttribute('aria-pressed', String(button.dataset.language === lang)));
          document.title = lang === 'en' ? 'Recall · Shared memory. Less context.' : 'Recall · Ortak bellek. Daha az bağlam.';
          document.querySelector('meta[name="description"]').content = lang === 'en' ? 'Local shared memory for AI coding tools. Recall uses SQLite FTS5 to retrieve relevant sentences instead of entire notes.' : 'Recall, AI kodlama araçlarınız için yerel ve paylaşılan bellek. SQLite FTS5 ile notların tamamını değil, ilgili cümleleri alın.';
          const title = document.querySelector('#memory-title');
          const desc = document.querySelector('#memory-desc');
          if (title) title.textContent = lang === 'en' ? 'Recall context selection' : 'Recall bağlam seçimi';
          if (desc) desc.textContent = lang === 'en' ? 'Local notes pass through SQLite FTS5. Only selected sentences are sent as context to an AI tool.' : 'Yerel notlar SQLite FTS5 ile aranır. Yalnızca seçilen cümleler AI aracına bağlam olarak gönderilir.';
          document.querySelector('.header-nav').setAttribute('aria-label', lang === 'en' ? 'Main navigation' : 'Ana gezinme');
          document.querySelector('.copy-status').textContent = '';
          try { localStorage.setItem('recall-lang', lang); } catch (_) {}
          document.dispatchEvent(new CustomEvent('recall:language', { detail: { lang } }));
        }
        languageButtons.forEach(button => button.addEventListener('click', () => setLanguage(button.dataset.language)));
        setLanguage(root.lang);
        const tabs = Array.from(document.querySelectorAll('[data-tab]'));
        const status = document.querySelector('.copy-status');
        function selectTab(tab, focus) {
          tabs.forEach(item => {
            const selected = item === tab;
            item.setAttribute('aria-selected', String(selected));
            item.tabIndex = selected ? 0 : -1;
            document.getElementById(item.getAttribute('aria-controls')).hidden = !selected;
          });
          status.textContent = '';
          if (focus) tab.focus();
        }
        tabs.forEach((tab, index) => {
          tab.addEventListener('click', () => selectTab(tab, false));
          tab.addEventListener('keydown', event => {
            let next;
            if (event.key === 'ArrowDown' || event.key === 'ArrowRight') next = (index + 1) % tabs.length;
            if (event.key === 'ArrowUp' || event.key === 'ArrowLeft') next = (index + tabs.length - 1) % tabs.length;
            if (event.key === 'Home') next = 0;
            if (event.key === 'End') next = tabs.length - 1;
            if (next !== undefined) { event.preventDefault(); selectTab(tabs[next], true); }
          });
        });
        const updateOrientation = () => document.querySelector('.steps').setAttribute('aria-orientation', matchMedia('(max-width:760px)').matches ? 'horizontal' : 'vertical');
        updateOrientation();
        window.addEventListener('resize', updateOrientation, {passive:true});
        document.querySelectorAll('.copy-button').forEach(button => button.addEventListener('click', async () => {
          const text = button.closest('.code-window').querySelector('code').textContent;
          button.disabled = true;
          try {
            if (!navigator.clipboard || !window.isSecureContext) throw new Error('clipboard unavailable');
            await navigator.clipboard.writeText(text);
            status.textContent = root.lang === 'en' ? 'Commands copied.' : 'Komutlar kopyalandı.';
          } catch (_) {
            const range = document.createRange();
            range.selectNodeContents(button.closest('.code-window').querySelector('code'));
            const selection = window.getSelection(); selection.removeAllRanges(); selection.addRange(range);
            status.textContent = root.lang === 'en' ? 'Clipboard unavailable. Commands selected; copy them manually.' : 'Panoya erişilemiyor. Komutlar seçildi; elle kopyalayın.';
          } finally { button.disabled = false; }
        }));
        let ticking = false;
        const progress = document.querySelector('.site-progress');
        function updateProgress() { const max = root.scrollHeight - innerHeight; progress.style.width = (max > 0 ? scrollY / max * 100 : 0) + '%'; ticking = false; }
        addEventListener('scroll', () => { if (!ticking) { requestAnimationFrame(updateProgress); ticking = true; } }, {passive:true});
        updateProgress();
      })();
    