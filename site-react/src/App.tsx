import { useState, useEffect, useRef } from 'react';
import Demo from './components/Demo';
import './App.css';

const internals = [
  { name: 'privacy.py', tr: 'Depolamadan önce filtrele.', en: 'Filter before storage.', bodyTr: 'Özel dizinler ve private:true notlar atlanır. Tanınan anahtar, token ve parola kalıpları yazma sırasında maskelenir.', bodyEn: 'Private directories and private:true notes are skipped. Recognized key, token and password patterns are redacted on write.' },
  { name: 'store.py · text.py', tr: 'Parçala, normalize et, sırala.', en: 'Chunk, normalize, rank.', bodyTr: 'Markdown parçaları SQLite FTS5 ile indekslenir. Türkçe/İngilizce normalizasyonu ve BM25 sıralaması ilgili kayıtları bulur.', bodyEn: 'Markdown chunks are indexed with SQLite FTS5. Turkish/English normalization and BM25 ranking find relevant records.' },
  { name: 'context.py', tr: 'Yalnızca ilgili cümleleri seç.', en: 'Select relevant sentences.', bodyTr: 'Varsayılan 350 token tahmini bütçesi içinde eşleşen cümleler seçilir. İlgili sonuç yoksa boş metin döner.', bodyEn: 'Matching sentences are selected within an estimated budget of 350 tokens by default. No relevant match returns an empty string.' },
  { name: 'tools.py', tr: 'Aynı belleği araçlar arasında kullan.', en: 'Use one memory across tools.', bodyTr: 'Claude Code için prompt/stop hook’ları; Hermes, OpenCode ve Codex için talimat dosyaları. Diğer CLI’lar add-tool ve run ile bağlanır.', bodyEn: 'Prompt/stop hooks for Claude Code; instruction files for Hermes, OpenCode and Codex. Other CLIs connect through add-tool and run.' },
];

const stepButtons = [
  {id:'setup',tr:'Kaynağı hazırla',en:'Prepare source'},
  {id:'query',tr:'Kaydet ve sorgula',en:'Save and query'},
  {id:'integrate',tr:'Araçları bağla',en:'Connect tools'},
  {id:'inspect',tr:'Kontrol et',en:'Inspect'}
];

const setup = `cd /path/to/recall
export PYTHONPATH="$PWD/src\${PYTHONPATH:+:$PYTHONPATH}"
python3 -m recall --help
alias recall='python3 -m recall'`;

const query = `recall index ~/ObsidianVault
recall save "Deploy uses a rolling update." --project api --title deploy
recall context "deploy strategy" --project api --budget 200
recall search "deploy" -n 3`;

const integrate = `recall install claude
recall install hermes
recall install opencode
recall install codex`;

const inspect = `recall doctor
recall stats --json
recall export --out memories.json
recall serve --port 8765`;

const python = `from recall import Store, build_context

store = Store()
store.add("Deploy uses a rolling update.", project="api")
text, matches = build_context(
    store, "deploy strategy", budget=200, project="api"
)
print(text)
store.close()`;

function App() {
  const [selectedTab, setSelectedTab] = useState('setup');
  const [copyStatus, setCopyStatus] = useState('');
  const progressRef = useRef<HTMLDivElement>(null);

  const [currentLang, setCurrentLang] = useState<'tr' | 'en'>('tr'); // default tr

  // Sync language state with html[lang] attribute
  useEffect(() => {
    if (typeof document === 'undefined') return;
    const updateFromDocument = () => {
      setCurrentLang(document.documentElement.lang as 'tr' | 'en');
    };
    updateFromDocument();
    document.addEventListener('recall:language', updateFromDocument);
    return () => document.removeEventListener('recall:language', updateFromDocument);
  }, []);

  const handleLanguageChange = (lang: 'tr' | 'en') => {
    if (typeof document === 'undefined') return;
    const root = document.documentElement;
    const newLang = lang === 'en' ? 'en' : 'tr';
    root.lang = newLang;
    // Update page metadata
    if (typeof document !== 'undefined') {
      document.title = newLang === 'en' 
        ? 'Recall · Shared memory. Less context.' 
        : 'Recall · Ortak bellek. Daha az bağlam.';
      const metaDesc = document.querySelector('meta[name="description"]') as HTMLMetaElement | null;
      if (metaDesc) {
        metaDesc.content = newLang === 'en'
          ? "Local shared memory for AI coding tools. Recall uses SQLite FTS5 to retrieve relevant sentences instead of entire notes."
          : "Recall, AI kodlama araçlarınız için yerel ve paylaşılan bellek. SQLite FTS5 ile notların tamamını değil, ilgili cümleleri alın.";
      }
      // Update diagram accessibility labels
      const diagramTitle = document.querySelector('#memory-title') as HTMLElement | null;
      const diagramDesc = document.querySelector('#memory-desc') as HTMLElement | null;
      if (diagramTitle) diagramTitle.textContent = newLang === 'en' ? 'Recall context selection' : 'Recall bağlam seçimi';
      if (diagramDesc) diagramDesc.textContent = newLang === 'en' 
        ? 'Local notes pass through SQLite FTS5. Only selected sentences are sent as context to an AI tool.'
        : 'Yerel notlar SQLite FTS5 ile aranır. Yalnızca seçilen cümleler AI aracına bağlam olarak gönderilir.';
      // Update ARIA labels
      document.querySelector('.header-nav')?.setAttribute('aria-label', newLang === 'en' ? 'Main navigation' : 'Ana gezinme');
    }
    setCopyStatus('');
    try { localStorage.setItem('recall-lang', newLang); } catch (_) {}
    document.dispatchEvent(new CustomEvent('recall:language', { detail: { lang: newLang } }));
    setCurrentLang(newLang);
  };

  const handleCopy = (text: string) => {
    if (typeof navigator === 'undefined') return;
    const lang = currentLang;
    if (navigator.clipboard?.writeText) {
      navigator.clipboard.writeText(text).then(() => {
        setCopyStatus(lang === 'en' ? 'Commands copied.' : 'Komutlar kopyalandı.');
      }).catch(() => fallbackCopy(text));
    } else {
      fallbackCopy(text);
    }
  };

  const fallbackCopy = (text: string) => {
    if (typeof document === 'undefined') return;
    const textarea = document.createElement('textarea');
    textarea.value = text;
    document.body.appendChild(textarea);
    textarea.select();
    try { document.execCommand('copy'); } catch (_) {}
    document.body.removeChild(textarea);
    const lang = currentLang;
    setCopyStatus(lang === 'en' 
      ? 'Clipboard unavailable. Commands selected; copy them manually.' 
      : 'Panoya erişilemiyor. Komutlar seçildi; elle kopyalayın.');
  };

  useEffect(() => {
    if (typeof document === 'undefined' || typeof window === 'undefined') return;
    // Language initialization
    try {
      const saved = localStorage.getItem('recall-lang');
      const current = document.documentElement.lang;
      if (saved && saved !== current) {
        document.documentElement.lang = saved;
      }
    } catch (_) {}

    // Scroll progress
    const updateProgress = () => {
      const max = document.documentElement.scrollHeight - window.innerHeight;
      if (progressRef.current && max > 0) {
        progressRef.current.style.width = (window.scrollY / max * 100) + '%';
      }
    };
    const handleScroll = () => {
      requestAnimationFrame(updateProgress);
    };
    window.addEventListener('scroll', handleScroll, { passive: true });
    updateProgress();
    return () => window.removeEventListener('scroll', handleScroll);
  }, []);

  const getTabContent = (tabId: string) => {
    switch(tabId) {
      case 'setup': return setup;
      case 'query': return query;
      case 'integrate': return integrate;
      case 'inspect': return inspect;
      default: return '';
    }
  };

  return (
    <>
      <a className="skip" href="#main">
        <span lang="tr">İçeriğe geç</span>
        <span lang="en">Skip to content</span>
      </a>
      <header className="site-header">
        <div className="wrap header-inner">
          <a className="wordmark" href="#" aria-label="Recall">
            <svg viewBox="0 0 28 28" aria-hidden="true">
              <path d="M5 23V5h10a6 6 0 0 1 0 12H5m10 0 8 6" fill="none" stroke="currentColor" strokeWidth="2.8" />
            </svg>
            recall
          </a>
          <nav className="header-nav" aria-label="Main">
            <a href="#demo"><span lang="tr">Deneyin</span><span lang="en">Try it</span></a>
            <a href="#internals"><span lang="tr">Nasıl çalışır?</span><span lang="en">Internals</span></a>
            <a href="#quickstart"><span lang="tr">Kurulum</span><span lang="en">Quickstart</span></a>
          </nav>
          <div className="language" role="group" aria-label="Language / Dil">
            <button type="button" onClick={() => handleLanguageChange('tr')} aria-label="Türkçe" aria-pressed={currentLang === 'tr'}>
              TR
            </button>
            <button type="button" onClick={() => handleLanguageChange('en')} aria-label="English" aria-pressed={currentLang === 'en'}>
              EN
            </button>
          </div>
        </div>
      </header>
      <main id="main">
        <section className="hero" aria-labelledby="hero-title">
          <div className="wrap">
            <div className="hero-grid">
              <div className="hero-copy hero-enter">
                <h1 id="hero-title">
                  <span lang="tr">Araç değişir.<br /><em>Bellek kalır.</em></span>
                  <span lang="en">Switch tools.<br /><em>Keep context.</em></span>
                </h1>
                <p className="hero-intro">
                  <span lang="tr">Claude Code'da aldığınız karar, sonraki oturumda kaybolmasın. Recall, yerel notlarınızdan ilgili cümleleri bulur ve kullandığınız AI aracına bağlam sağlar.</span>
                  <span lang="en">A decision made in Claude Code should survive the next session. Recall finds relevant sentences in your local notes and supplies context to the AI tool you use.</span>
                </p>
                <div className="hero-actions">
                  <a className="button" href="#quickstart">
                    <span lang="tr">Yerel olarak kur</span>
                    <span lang="en">Set up locally</span>
                    <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true">
                      <path d="M3 10h13m-5-5 5 5-5 5" />
                    </svg>
                  </a>
                  <a className="text-link" href="#demo">
                    <span lang="tr">Bağlam seçimini gör</span>
                    <span lang="en">See context selection</span>
                    <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true">
                      <path d="M10 3v13m-5-5 5 5 5-5" />
                    </svg>
                  </a>
                </div>
                <p className="hero-note">
                  <span lang="tr">Python 3.9+ · SQLite FTS5 · Harici çalışma runtime bağımlılığı yok</span>
                  <span lang="en">Python 3.9+ · SQLite FTS5 · No external runtime dependencies</span>
                </p>
              </div>
              <figure className="hero-figure">
                <svg viewBox="0 0 560 420" role="img" aria-labelledby="memory-title memory-desc">
                  <title id="memory-title">Recall bağlam seçimi</title>
                  <desc id="memory-desc">Yerel notlar SQLite FTS5 ile aranır. Yalnızca seçilen cümleler AI aracına bağlam olarak gönderilir.</desc>
                  <rect x="0" y="0" width="560" height="420" fill="#fafaf8" />
                  <text x="62" y="381" textAnchor="middle" className="diagram-text">NOTES STAY LOCAL</text>
                  <text x="485" y="381" textAnchor="end" className="diagram-text">SENTENCES BECOME CONTEXT</text>
                </svg>
                <figcaption>
                  <span lang="tr">Örnek veri · not → eşleşme → bağlam</span>
                  <span lang="en">Illustrative data · note → match → context</span>
                  <span>recall / context.py</span>
                </figcaption>
              </figure>
            </div>
            <div className="hero-strip">
              <p><span lang="tr">Aynı yerel bellek.</span><span lang="en">The same local memory.</span></p>
              <div className="tool-list">
                <span>Claude Code</span><span>Hermes</span><span>OpenCode</span><span>Codex</span><span>Python API</span>
              </div>
            </div>
          </div>
        </section>

        <section className="manifesto">
          <div className="wrap manifesto-inner">
            <h2>
              <span lang="tr">Notun tamamı değil.<br />Gereken cümle.</span>
              <span lang="en">The sentence you need.<br />Not the entire note.</span>
            </h2>
            <div>
              <p>
                <span lang="tr">Proje kararları, kurulum notları, geçmiş oturumlar. Hepsini her soruya eklemek yerine Recall, soruyla eşleşen cümleleri seçer.</span>
                <span lang="en">Project decisions, setup notes, previous sessions. Instead of attaching all of them to every question, Recall selects sentences that match.</span>
              </p>
              <p>
                <span lang="tr">Bağlam için varsayılan bütçe <strong>350 tahmini token.</strong> Eşleşme yoksa eklenen bağlam da yok.</span>
                <span lang="en">The default context budget is <strong>350 estimated tokens.</strong> No match means no added context.</span>
              </p>
            </div>
          </div>
        </section>

        <section className="section" id="demo" aria-labelledby="demo-heading">
          <div className="wrap">
            <div className="section-head">
              <h2 id="demo-heading">
                <span lang="tr">Bağlamı yakından görün.</span>
                <span lang="en">Look inside the context.</span>
              </h2>
              <p>
                <span lang="tr">Bir notla başlayın. Soruyu değiştirin. AI aracına gönderilecek seçimin nasıl küçüldüğünü görün.</span>
                <span lang="en">Start with a note. Change the query. See how the selected context gets smaller before it reaches your AI tool.</span>
              </p>
            </div>
            <div className="demo-shell">
              <p className="sample-caption">
                <span lang="tr">Etkileşimli örnek. Veriler temsili; tarayıcıda gerçek notlarınız okunmaz.</span>
                <span lang="en">Interactive illustration. Sample data only; your real notes are not read in the browser.</span>
              </p>
              <Demo />
            </div>
          </div>
        </section>

        <section className="mechanism" id="internals" aria-labelledby="internals-heading">
          <div className="wrap">
            <div className="mechanism-grid">
              <div className="mechanism-intro">
                <h2 id="internals-heading">
                  <span lang="tr">İçeride olanlar.</span>
                  <span lang="en">What happens inside.</span>
                </h2>
                <p>
                  <span lang="tr">Embedding servisi yok. Ayrı bir vektör veritabanı yok. Python standart kütüphanesi ve yerel SQLite dosyası var.</span>
                  <span lang="en">No embedding service. No separate vector database. Python's standard library and a local SQLite file do the work.</span>
                </p>
                <span className="source-note mono">src/recall/</span>
              </div>
              <ul className="mechanism-list">
                {internals.map(item => (
                  <li key={item.name}>
                    <code>{item.name}</code>
                    <h3>
                      <span lang="tr">{item.tr}</span>
                      <span lang="en">{item.en}</span>
                    </h3>
                    <p>
                      <span lang="tr">{item.bodyTr}</span>
                      <span lang="en">{item.bodyEn}</span>
                    </p>
                  </li>
                ))}
              </ul>
            </div>
            <div className="architecture-foot">
              <span lang="tr">Ortak cache, her yazmada güncellenen nesil numarasına bağlıdır.</span>
              <span lang="en">A shared cache is keyed to a generation counter updated on writes.</span>
              <span>SQLite · WAL · BM25</span>
            </div>
          </div>
        </section>

        <section className="ownership" aria-labelledby="ownership-heading">
          <div className="wrap ownership-grid">
            <div>
              <h2 id="ownership-heading">
                <span lang="tr">Notlar yerelde.<br />Seçilen bağlam araçta.</span>
                <span lang="en">Notes stay local.<br />Context goes to the tool.</span>
              </h2>
              <p className="privacy-caveat">
                <span lang="tr"><strong>Filtre, güvenlik garantisi değildir.</strong> Redaksiyon tanınan kalıplara dayanır. Hassat notları ayrı tutun ve AI aracınızın veri politikasını kontrol edin.</span>
                <span lang="en"><strong>A filter is not a security guarantee.</strong> Redaction relies on recognized patterns. Keep sensitive notes separate and check your AI tool's data policy.</span>
              </p>
            </div>
            <dl>
              <div>
                <dt><span lang="tr">Diskinizde ne tutulur?</span><span lang="en">What stays on disk?</span></dt>
                <dd>
                  <span lang="tr">Filtrelenmiş notlar, indeks, cache ve kullanım kayıtları <code>~/.recall/recall.db</code> içinde. Konumu <code>RECALL_HOME</code> ile değiştirin.</span>
                  <span lang="en">Filtered notes, the index, cache and usage records in <code>~/.recall/recall.db</code>. Set <code>RECALL_HOME</code> to change the location.</span>
                </dd>
              </div>
              <div>
                <dt><span lang="tr">AI aracı ne alır?</span><span lang="en">What does the AI tool receive?</span></dt>
                <dd>
                  <span lang="tr">Bağlam akışında, bütçe içinde seçilen eşleşen cümleleri ve kaynak başlıklarını alır. Tüm not varsayılan olarak eklenmez.</span>
                  <span lang="en">The context workflow supplies matching sentences and source titles within the budget. It does not attach entire notes by default.</span>
                </dd>
              </div>
              <div>
                <dt><span lang="tr">Yerel web arayüzü</span><span lang="en">Local web interface</span></dt>
                <dd>
                  <span lang="tr"><code>recall serve</code> yalnızca <code>127.0.0.1</code> üzerinde açılır. Arama, son kayıtlar ve tasarruf verilerini tarayıcıda gösterir.</span>
                  <span lang="en"><code>recall serve</code> binds only to <code>127.0.0.1</code>. Browse search results, recent memories and savings locally.</span>
                </dd>
              </div>
            </dl>
          </div>
        </section>

        <section className="section quickstart" id="quickstart" aria-labelledby="quickstart-heading">
          <div className="wrap">
            <div className="section-head">
              <h2 id="quickstart-heading">
                <span lang="tr">Terminalden başlayın.</span>
                <span lang="en">Start in your terminal.</span>
              </h2>
              <p>
                <span lang="tr">Yerel kaynak kopyanızdan çalıştırın. Python 3.9+ ve FTS5 destekli SQLite gerekir.</span>
                <span lang="en">Run from your local source checkout. Requires Python 3.9+ and SQLite with FTS5 support.</span>
              </p>
            </div>
            <div className="quickstart-grid">
              <div className="steps" role="tablist" aria-label="Quickstart">
                {stepButtons.map((step, i) => (
                  <button 
                    key={step.id}
                    type="button" 
                    role="tab"
                    id={`tab-${step.id}`}
                    aria-controls={`panel-${step.id}`}
                    aria-selected={selectedTab === step.id}
                    tabIndex={selectedTab === step.id ? 0 : -1}
                    onClick={() => setSelectedTab(step.id)}
                    onKeyDown={(e) => {
                      const keys = ['ArrowDown','ArrowRight','ArrowUp','ArrowLeft','Home','End'];
                      if (!keys.includes(e.key)) return;
                      e.preventDefault();
                      let next;
                      if (e.key === 'ArrowDown' || e.key === 'ArrowRight') next = (i + 1) % stepButtons.length;
                      if (e.key === 'ArrowUp' || e.key === 'ArrowLeft') next = (i + stepButtons.length - 1) % stepButtons.length;
                      if (e.key === 'Home') next = 0;
                      if (e.key === 'End') next = stepButtons.length - 1;
                      if (next !== undefined) setSelectedTab(stepButtons[next].id);
                    }}
                  >
                    <span>{String(i+1).padStart(2,'0')}</span>
                    <span lang="tr">{step.tr}</span>
                    <span lang="en">{step.en}</span>
                    <svg className="step-arrow" viewBox="0 0 20 20" stroke="currentColor" fill="none" aria-hidden="true">
                      <path d="M3 10h13m-5-5 5 5-5 5"/>
                    </svg>
                  </button>
                ))}
              </div>
              <div>
                {stepButtons.map(step => (
                  <div 
                    key={step.id}
                    role="tabpanel" 
                    id={`panel-${step.id}`}
                    aria-labelledby={`tab-${step.id}`}
                    tabIndex={0}
                    hidden={selectedTab !== step.id}
                  >
                    <div className="code-window">
                      <div className="code-toolbar">
                        <span className="mono">
                          {step.id === 'setup' && 'sh · source checkout'}
                          {step.id === 'query' && 'sh · recall'}
                          {step.id === 'integrate' && 'sh · agent integration'}
                          {step.id === 'inspect' && 'sh · diagnostics'}
                        </span>
                        <button className="copy-button" type="button" onClick={() => handleCopy(getTabContent(step.id))}>
                          <span lang="tr">Kopyala</span>
                          <span lang="en">Copy</span>
                        </button>
                      </div>
                      <pre><code>{getTabContent(step.id)}</code></pre>
                    </div>
                    {step.id === 'setup' && (
                      <p className="panel-description">
                        <span lang="tr"><code>/path/to/recall</code> yerine kendi kaynak dizininizi yazın. Bu ayarlar mevcut terminal için geçerlidir. <code>PYTHONPATH</code>, <code>src/</code> paketini görünür kılar; alias, sonraki komutlarda <code>recall</code> kısaltmasını sağlar.</span>
                        <span lang="en">Replace <code>/path/to/recall</code> with your checkout path. These settings apply to the current shell. <code>PYTHONPATH</code> exposes the <code>src/</code> package; the alias makes the following <code>recall</code> commands available.</span>
                      </p>
                    )}
                    {step.id === 'query' && (
                      <p className="panel-description">
                        <span lang="tr">İndekslemek istediğiniz klasörü seçin. <code>.md</code> ve <code>.txt</code> dosyaları artımlı olarak işlenir. <code>--project</code> ile arama kapsamını, <code>--budget</code> ile tahmini bağlam bütçesini belirleyin.</span>
                        <span lang="en">Choose the folder to index. <code>.md</code> and <code>.txt</code> files are processed incrementally. Scope retrieval with <code>--project</code> and set an estimated context budget with <code>--budget</code>.</span>
                      </p>
                    )}
                    {step.id === 'integrate' && (
                      <p className="panel-description">
                        <span lang="tr">Yalnızca kullandığınız araçların komutlarını çalıştırın. Claude ayarlarına hook eklenir. Diğer araçların <code>AGENTS.md</code> dosyasına kullanım talimatı yazılır. Kaldırmak için aynı komuta <code>--remove</code> ekleyin.</span>
                        <span lang="en">Run only the commands for tools you use. Claude gets settings hooks. Other tools receive usage instructions in their <code>AGENTS.md</code> files. Add <code>--remove</code> to the same command to uninstall.</span>
                      </p>
                    )}
                    {step.id === 'inspect' && (
                      <p className="panel-description">
                        <span lang="tr"><code>doctor</code> bellek sağlığını kontrol eder. <code>stats</code> gerçek kullanım verilerini gösterir. Dışa aktarılan dosya not içeriği barındırır; güvenli tutun. Web arayüzü <code>http://127.0.0.1:8765</code> adresinde açılır.</span>
                        <span lang="en"><code>doctor</code> checks memory health. <code>stats</code> reports actual usage. Exports contain note contents; keep them safe. The web interface opens at <code>http://127.0.0.1:8765</code>.</span>
                      </p>
                    )}
                  </div>
                ))}
                <p className="copy-status" aria-live="polite" role="status">{copyStatus}</p>
              </div>
            </div>
            <div className="setup-foot">
              <span lang="tr">Hook kurulumu için kaynak dizininizi ve Python yolunu erişilebilir tutun.</span>
              <span lang="en">Keep the source checkout and Python path available for installed hooks.</span>
              <span>python3 -m recall --help</span>
            </div>
            <div className="api-row">
              <div>
                <h3>
                  <span lang="tr">Python'dan da çağırın.</span>
                  <span lang="en">Call it from Python.</span>
                </h3>
                <p>
                  <span lang="tr">CLI ile aynı Store ve bağlam seçimi. Kendi aracınızda bütçeyi ve proje kapsamını açıkça belirleyin.</span>
                  <span lang="en">The same Store and context selection as the CLI. Set the budget and project scope explicitly in your own tool.</span>
                </p>
              </div>
              <pre><code>{python}</code></pre>
            </div>
          </div>
        </section>

        <section className="section" aria-labelledby="questions-heading">
          <div className="wrap details-grid">
            <h2 id="questions-heading">
              <span lang="tr">Kurulumdan önce.</span>
              <span lang="en">Before you install.</span>
            </h2>
            <div>
              <details>
                <summary>
                  <span lang="tr">Bu bir anlamsal arama servisi mi?</span>
                  <span lang="en">Is this a semantic search service?</span>
                  <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" aria-hidden="true">
                    <path d="M10 3v14M3 10h14"/>
                  </svg>
                </summary>
                <p>
                  <span lang="tr">Hayır. Recall, SQLite FTS5 ve BM25 ile sözcük tabanlı arama yapar. Türkçe/İngilizce normalizasyonu, takma adlar ve sınırlı yazım düzeltmesi kullanır. Embedding veya reranker içermez.</span>
                  <span lang="en">No. Recall uses lexical retrieval with SQLite FTS5 and BM25, Turkish/English normalization, aliases and limited spelling correction. It does not include embeddings or a reranker.</span>
                </p>
              </details>
              <details>
                <summary>
                  <span lang="tr">Token tasarrufu ne kadar?</span>
                  <span lang="en">How many tokens does it save?</span>
                  <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" aria-hidden="true">
                    <path d="M10 3v14M3 10h14"/>
                  </svg>
                </summary>
                <p>
                  <span lang="tr">README, tüm notu göndermeye kıyasla %92–95 azalma bildirir. Bu sabit bir garanti değildir. Sonuç, not uzunluğuna, soruya ve bütçeye bağlıdır. Token sayıları tahminidir; kendi kullanımınızı <code>recall stats</code> ile izleyin.</span>
                  <span lang="en">The README reports a 92–95% reduction compared with sending entire notes. This is not a fixed guarantee. Results depend on note length, query and budget. Token counts are estimates; track your own usage with <code>recall stats</code>.</span>
                </p>
              </details>
              <details>
                <summary>
                  <span lang="tr">Her araç otomatik kaydeder mi?</span>
                  <span lang="en">Does every tool save automatically?</span>
                  <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" aria-hidden="true">
                    <path d="M10 3v14M3 10h14"/>
                  </svg>
                </summary>
                <p>
                  <span lang="tr">Entegrasyonlar aynı değildir. Claude Code'un prompt/stop hook'ları bağlam ekler ve tamamlanan konuşmayı kaydeder. Hermes, OpenCode ve Codex kurulumu kullanım talimatı ekler. Elle kayıt için <code>recall save</code> kullanın.</span>
                  <span lang="en">Integrations differ. Claude Code prompt/stop hooks inject context and save finished turns. Hermes, OpenCode and Codex installation adds usage instructions. Use <code>recall save</code> for explicit writes.</span>
                </p>
              </details>
              <details>
                <summary>
                  <span lang="tr">Bir bilgi değişirse ne olur?</span>
                  <span lang="en">What if a fact changes?</span>
                  <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" aria-hidden="true">
                    <path d="M10 3v14M3 10h14"/>
                  </svg>
                </summary>
                <p>
                  <span lang="tr"><code>recall correct</code> yeni kaydı oluşturur; eski kayıt geçmiş olarak kalır. Tekrarlanan içerik tekilleştirilir. Bir kaydı silmek için ayrıca <code>recall forget</code> komutu vardır.</span>
                  <span lang="en"><code>recall correct</code> creates a replacement and keeps the old record as history. Duplicate content is deduplicated. A separate <code>recall forget</code> command deletes a memory.</span>
                </p>
              </details>
            </div>
          </div>
        </section>

        <section className="closing">
          <div className="wrap closing-inner">
            <h2>
              <span lang="tr">Bir sonraki oturuma<br /><em>bağlamla başlayın.</em></span>
              <span lang="en">Start the next session<br /><em>with context.</em></span>
            </h2>
            <a className="button" href="#quickstart">
              <span lang="tr">Kurulum komutlarını aç</span>
              <span lang="en">Open setup commands</span>
              <svg viewBox="0 0 20 20" fill="none" stroke="currentColor" strokeWidth="1.5" aria-hidden="true">
                <path d="M3 10h13m-5-5 5 5-5 5"/>
              </svg>
            </a>
          </div>
        </section>
      </main>
      <footer className="footer">
        <div className="wrap footer-inner">
          <a className="wordmark" href="#" aria-label="Recall">
            <svg viewBox="0 0 28 28" aria-hidden="true">
              <path d="M5 23V5h10a6 6 0 0 1 0 12H5m10 0 8 6" fill="none" stroke="currentColor" strokeWidth="2.8" />
            </svg>
            recall
          </a>
          <p>MIT · Python 3.9+ · SQLite FTS5 <span lang="tr">· Yerel kaynak kopyasından çalışır</span><span lang="en">· Runs from a local source checkout</span></p>
          <a href="#"><span lang="tr">Başa dön ↑</span><span lang="en">Back to top ↑</span></a>
        </div>
      </footer>
      <div className="site-progress" ref={progressRef} aria-hidden="true" />
    </>
  );
}

export default App;