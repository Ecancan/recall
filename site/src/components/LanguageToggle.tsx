import React, { useEffect } from 'react';

const LanguageToggle: React.FC = () => {
  useEffect(() => {
    const root = document.documentElement;
    const languageButtons = document.querySelectorAll('[data-language]');
    function setLanguage(language: string) {
      const lang = language === 'en' ? 'en' : 'tr';
      root.lang = lang;
      languageButtons.forEach(button => button.setAttribute('aria-pressed', String(button.dataset.language === lang)));
      document.title = lang === 'en' ? 'Recall · Shared memory. Less context.' : 'Recall · Ortak bellek. Daha az bağlam.';
      const metaDesc = document.querySelector('meta[name="description"]');
      if (metaDesc) metaDesc.content = lang === 'en'
        ? 'Local shared memory for AI coding tools. Recall uses SQLite FTS5 to retrieve relevant sentences instead of entire notes.'
        : 'Recall, AI kodlama araçlarınız için yerel ve paylaşılan bellek. SQLite FTS5 ile notların tamamını değil, ilgili cümleleri alın.';
      const titleEl = document.querySelector('#memory-title');
      const descEl = document.querySelector('#memory-desc');
      if (titleEl) titleEl.textContent = lang === 'en' ? 'Recall context selection' : 'Recall bağlam seçimi';
      if (descEl) descEl.textContent = lang === 'en'
        ? 'Local notes pass through SQLite FTS5. Only selected sentences are sent as context to an AI tool.'
        : 'Yerel notlar SQLite FTS5 ile aranır. Yalnızca seçilen cümleler AI aracına bağlam olarak gönderilir.';
      const nav = document.querySelector('.header-nav');
      if (nav) nav.setAttribute('aria-label', lang === 'en' ? 'Main navigation' : 'Ana gezinme');
      const copyStatus = document.querySelector('.copy-status');
      if (copyStatus) copyStatus.textContent = '';
      try { localStorage.setItem('recall-lang', lang); } catch (_) {}
      document.dispatchEvent(new CustomEvent('recall:language', { detail: { lang } }));
    }
    languageButtons.forEach(button => button.addEventListener('click', () => setLanguage(button.dataset.language!)));
    setLanguage(root.lang);
  }, []);

  return (
    <div className="language" role="group" aria-label="Language / Dil">
      <button type="button" data-language="tr" aria-label="Türkçe" aria-pressed="true">TR</button>
      <button type="button" data-language="en" aria-label="English" aria-pressed="false">EN</button>
    </div>
  );
};

export default LanguageToggle;