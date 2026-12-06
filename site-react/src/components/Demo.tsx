import { useState, useEffect, useRef } from 'react';

const SYNTHETIC_NOTE = {
  full: `# Meeting Notes - Product Sync

## Date: 2024-01-15
## Participants: Alice (PM), Bob (Engineering), Charlie (Design)

### Agenda
1. Review Q4 OKR progress
2. Discuss new feature requirements
3. Technical debt assessment
4. Timeline adjustments

### Key Decisions
- Move launch date to March 10th to accommodate additional testing
- Prioritize user feedback integration over new analytics dashboard
- Allocate 15% sprint capacity for technical debt reduction

### Action Items
- [ ] Alice: Finalize user research plan by Friday
- [ ] Bob: Update architecture diagrams with new endpoints
- [ ] Charlie: Create high‑fidelity prototypes for user testing

### Technical Details
The new authentication layer must support OAuth2.0 and SAML 2.0.
Performance benchmarks: average response time ≤ 200ms for 95th percentile.
Database migration scheduled for next sprint; 2‑hour downtime window needed.

### Next Steps
Schedule follow‑up in two weeks to evaluate prototype feedback and adjust roadmap.`,

  compact: `Product Sync meeting:
• Launch moved to March 10
• Prioritize user feedback over analytics dashboards
• 15% sprint capacity for technical debt

Actions:
• Alice: research plan by Friday
• Bob: architecture diagrams update
• Charlie: high‑fidelity prototypes

Tech:
• Auth: OAuth2 + SAML support
• Performance: <200ms 95th percentile
• DB migration: 2h downtime next sprint`
};

// Bilingual texts
const texts = {
  tr: {
    demoTitle: 'Bağlam seçimi örneği',
    demoSubtitle: 'Tam not ile seçilmiş cümleleri karşılaştırın.',
    view: 'Görünüm:',
    fullNote: 'Tam not',
    onlyContext: 'Sadece bağlam',
    searchInNote: 'Notta ara:',
    searchPlaceholder: 'launch, technical debt...',
    fullNoteLabel: 'Tam not (gösterim)',
    chars: 'Krk:',
    saved: 'Tasarruf:',
    recallContext: 'Recall bağlamı (seçilmiş)',
    matches: 'Eşleşmeler',
    noMatch: 'Arama terimi hiçbir yerde bulunamadı.',
    explanation: `Recall, kullanıcı notlarının tamamını AI aracına göndermez; sorgu ile eşleşen cümleleri seçer. Bu örnek bir toplantı notunda seçim işlemini gösterir.`,
    note: 'Bu not gerçek veri değil; yalnızca eğitim amaçlıdır.'
  },
  en: {
    demoTitle: 'Context selection demo',
    demoSubtitle: 'Compare the original note with the extracted context.',
    view: 'View:',
    fullNote: 'Full note',
    onlyContext: 'Only context',
    searchInNote: 'Search in note:',
    searchPlaceholder: 'launch, technical debt...',
    fullNoteLabel: 'Full note (original)',
    chars: 'Chars:',
    saved: 'Saved:',
    recallContext: 'Recall context (selected)',
    matches: 'Matches',
    noMatch: 'Search term not found.',
    explanation: `Recall does not send entire user notes to the AI tool; it selects sentences that match the query. This example illustrates the selection process on a sample meeting note.`,
    note: 'This note is not real data; it\'s for illustration only.'
  }
};

function highlightText(text: string, searchTerm: string): string {
  if (!searchTerm.trim()) return text;
  const escaped = searchTerm.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const regex = new RegExp(`(${escaped})`, 'gi');
  return text.replace(regex, '<mark>$1</mark>');
}

export default function Demo() {
  const [mode, setMode] = useState<'full' | 'compact'>('compact');
  const [search, setSearch] = useState('');
  const [matches, setMatches] = useState<string[]>([]);
  const [showResults, setShowResults] = useState(false);
  const [showNoMatch, setShowNoMatch] = useState(false);
  const [lang, setLang] = useState<'tr' | 'en'>('tr');
  const [fullCharCount, setFullCharCount] = useState(SYNTHETIC_NOTE.full.length);
  const [compactCharCount, setCompactCharCount] = useState(SYNTHETIC_NOTE.compact.length);
  const searchInputRef = useRef<HTMLInputElement>(null);

  const t = texts[lang];

  const performSearch = (term: string) => {
    if (!term.trim()) {
      setMatches([]);
      setShowResults(false);
      setShowNoMatch(false);
      return;
    }

    const combined = `${SYNTHETIC_NOTE.full} ${SYNTHETIC_NOTE.compact}`;
    const regex = new RegExp(`([^.!?]*${term}[^.!?]*[.!?])`, 'gi');
    const found = combined.match(regex) || [];
    
    setMatches(found.map(m => m.trim()));
    setShowResults(found.length > 0);
    setShowNoMatch(found.length === 0);
  };

  const handleSearchChange = (e: React.ChangeEvent<HTMLInputElement>) => {
    const value = e.target.value;
    setSearch(value);
    performSearch(value);
  };

  const clearSearch = () => {
    setSearch('');
    setMatches([]);
    setShowResults(false);
    setShowNoMatch(false);
    if (searchInputRef.current) searchInputRef.current.focus();
  };

  useEffect(() => {
    // Language detection
    const detected = document.documentElement.lang as 'tr' | 'en';
    if (detected === 'tr' || detected === 'en') {
      setLang(detected);
    }
  }, []);

  useEffect(() => {
    // Update char counts
    setFullCharCount(SYNTHETIC_NOTE.full.length);
    setCompactCharCount(SYNTHETIC_NOTE.compact.length);
  }, []);

  const reductionPercent = Math.round((1 - compactCharCount / fullCharCount) * 100);

  return (
    <div id="demo" className="demo-container">
      <div className="demo-header">
        <h2 className="demo-title">
          <span lang="tr">{t.demoTitle}</span>
          <span lang="en">{t.demoTitle}</span>
        </h2>
        <p className="demo-subtitle">
          <span lang="tr">{t.demoSubtitle}</span>
          <span lang="en">{t.demoSubtitle}</span>
        </p>
      </div>

      <div className="demo-controls">
        <div className="mode-selector">
          <span className="control-label">
            <span lang="tr">{t.view}</span>
            <span lang="en">{t.view}</span>
          </span>
          <div className="button-group">
            <button 
              id="btn-full" 
              className={`mode-btn ${mode === 'full' ? 'active' : ''}`}
              onClick={() => setMode('full')}
            >
              <span lang="tr">{t.fullNote}</span>
              <span lang="en">{t.fullNote}</span>
            </button>
            <button 
              id="btn-compact" 
              className={`mode-btn ${mode === 'compact' ? 'active' : ''}`}
              onClick={() => setMode('compact')}
            >
              <span lang="tr">{t.onlyContext}</span>
              <span lang="en">{t.onlyContext}</span>
            </button>
          </div>
        </div>

        <div className="search-section">
          <div className="search-input-wrapper">
            <label htmlFor="search-input" className="search-label">
              <span lang="tr">{t.searchInNote}</span>
              <span lang="en">{t.searchInNote}</span>
            </label>
            <input
              type="text"
              id="search-input"
              ref={searchInputRef}
              className="search-input"
              placeholder={t.searchPlaceholder}
              value={search}
              onChange={handleSearchChange}
            />
            <button 
              id="clear-search" 
              className="clear-btn" 
              title="Clear search"
              aria-label="Clear"
              onClick={clearSearch}
            >
              <svg viewBox="0 0 20 20" width="16" height="16" fill="none" stroke="currentColor" aria-hidden="true">
                <path d="M5 5l10 10M15 5L5 15" />
              </svg>
            </button>
          </div>
        </div>
      </div>

      <div className="demo-content">
        <div className={`content-window full-content ${mode !== 'full' ? 'hidden' : ''}`} id="full-content">
          <div className="window-header">
            <span className="window-title">
              <span lang="tr">{t.fullNoteLabel}</span>
              <span lang="en">{t.fullNoteLabel}</span>
            </span>
            <div className="stats">
              <span className="stat">
                <span lang="tr">{t.chars}</span>
                <span lang="en">{t.chars}</span>
                <span id="full-char-count" className="stat-value">{fullCharCount}</span>
              </span>
              <span className="stat">
                <span lang="tr">{t.saved}</span>
                <span lang="en">{t.saved}</span>
                <span id="full-reduction" className="stat-value">0%</span>
              </span>
            </div>
          </div>
          <pre 
            id="full-text" 
            className="content-text mono"
            dangerouslySetInnerHTML={{ __html: highlightText(SYNTHETIC_NOTE.full, search) }}
          />
        </div>

        <div className={`content-window compact-content ${mode !== 'compact' ? 'hidden' : ''}`} id="compact-content">
          <div className="window-header">
            <span className="window-title">
              <span lang="tr">{t.recallContext}</span>
              <span lang="en">{t.recallContext}</span>
            </span>
            <div className="stats">
              <span className="stat">
                <span lang="tr">{t.chars}</span>
                <span lang="en">{t.chars}</span>
                <span id="compact-char-count" className="stat-value">{compactCharCount}</span>
              </span>
              <span className="stat">
                <span lang="tr">{t.saved}</span>
                <span lang="en">{t.saved}</span>
                <span id="compact-reduction" className="stat-value">{reductionPercent}%</span>
              </span>
            </div>
          </div>
          <pre 
            id="compact-text" 
            className="content-text mono"
            dangerouslySetInnerHTML={{ __html: highlightText(SYNTHETIC_NOTE.compact, search) }}
          />
        </div>
      </div>

      {showResults && (
        <div id="search-results" className="search-results">
          <div className="results-header">
            <h3>
              <span lang="tr">{t.matches}</span>
              <span lang="en">{t.matches}</span>
              <span id="results-count" className="results-count"> ({matches.length})</span>
            </h3>
          </div>
          <div id="results-list" className="results-list">
            {matches.map((match, idx) => (
              <div key={idx} className="result-item" dangerouslySetInnerHTML={{ __html: highlightText(match, search) }} />
            ))}
          </div>
        </div>
      )}

      {showNoMatch && (
        <div id="no-match" className="no-match">
          <div className="no-match-icon">🔍</div>
          <p>
            <span lang="tr">{t.noMatch}</span>
            <span lang="en">{t.noMatch}</span>
          </p>
        </div>
      )}

      <div className="demo-explanation">
        <p>
          <span lang="tr">{t.explanation}</span>
          <span lang="en">{t.explanation}</span>
        </p>
        <p className="note">
          <em>
            <span lang="tr">{t.note}</span>
            <span lang="en">{t.note}</span>
          </em>
        </p>
      </div>

      <style>{`
        .demo-container {
          --demo-bg: #faf9f6;
          --demo-surface: #fff;
          --demo-border: #d8d8d3;
          --demo-border-dark: #aaa;
          --demo-text: #111;
          --demo-muted: #60605d;
          --demo-accent: #111;
          --demo-accent-light: #eee;
          --demo-radius: 8px;
          font-family: -apple-system, BlinkMacSystemFont, 'Segoe UI', system-ui, sans-serif;
          background: var(--demo-bg);
          border: 1px solid var(--demo-border);
          border-radius: var(--demo-radius);
          padding: 2rem;
          max-width: 100%;
        }
        .demo-header {
          margin-bottom: 1.5rem;
        }
        .demo-title {
          font-size: 1.5rem;
          font-weight: 500;
          margin: 0 0 0.5rem 0;
          color: var(--demo-text);
        }
        .demo-subtitle {
          color: var(--demo-muted);
          margin: 0;
          font-size: 0.95rem;
        }
        .demo-controls {
          display: flex;
          flex-wrap: wrap;
          gap: 1.5rem;
          margin-bottom: 1.5rem;
        }
        .mode-selector {
          display: flex;
          align-items: center;
          gap: 0.75rem;
        }
        .control-label {
          font-size: 0.9rem;
          color: var(--demo-muted);
        }
        .button-group {
          display: flex;
          border: 1px solid var(--demo-border);
          border-radius: 6px;
          overflow: hidden;
        }
        .mode-btn {
          padding: 0.5rem 1rem;
          background: white;
          border: none;
          font-size: 0.85rem;
          cursor: pointer;
          transition: background 0.2s;
        }
        .mode-btn:hover {
          background: #f5f5f5;
        }
        .mode-btn.active {
          background: var(--demo-accent);
          color: white;
        }
        .search-section {
          flex: 1;
          min-width: 250px;
        }
        .search-input-wrapper {
          position: relative;
        }
        .search-label {
          display: block;
          font-size: 0.9rem;
          color: var(--demo-muted);
          margin-bottom: 0.3rem;
        }
        .search-input {
          width: 100%;
          padding: 0.5rem 2.25rem 0.5rem 0.75rem;
          border: 1px solid var(--demo-border);
          border-radius: 6px;
          font-size: 0.9rem;
        }
        .clear-btn {
          position: absolute;
          right: 0.5rem;
          top: 50%;
          transform: translateY(-50%);
          background: none;
          border: none;
          padding: 0.25rem;
          cursor: pointer;
          color: var(--demo-muted);
        }
        .demo-content {
          display: grid;
          grid-template-columns: 1fr;
          gap: 1.5rem;
        }
        .content-window {
          background: var(--demo-surface);
          border: 1px solid var(--demo-border);
          border-radius: var(--demo-radius);
          overflow: hidden;
        }
        .content-window.hidden {
          display: none;
        }
        .content-window.active {
          display: block;
        }
        .window-header {
          display: flex;
          justify-content: space-between;
          align-items: center;
          padding: 0.75rem 1rem;
          border-bottom: 1px solid var(--demo-border);
          background: var(--demo-bg);
        }
        .window-title {
          font-size: 0.9rem;
          font-weight: 500;
        }
        .stats {
          display: flex;
          gap: 1rem;
          font-size: 0.8rem;
        }
        .stat {
          color: var(--demo-muted);
        }
        .stat-value {
          color: var(--demo-text);
          font-weight: 500;
          margin-left: 0.25rem;
        }
        .content-text {
          margin: 0;
          padding: 1rem;
          font-family: 'JetBrains Mono', 'Cascadia Code', Consolas, monospace;
          font-size: 0.85rem;
          line-height: 1.5;
          white-space: pre-wrap;
          max-height: 350px;
          overflow-y: auto;
          color: var(--demo-text);
        }
        .content-text mark {
          background: #fffac8;
          padding: 0 0.15rem;
          border-radius: 2px;
        }
        .search-results {
          margin-top: 1rem;
          background: white;
          border: 1px solid var(--demo-border);
          border-radius: var(--demo-radius);
          padding: 1rem;
        }
        .results-header {
          margin-bottom: 0.75rem;
          display: flex;
          align-items: center;
          gap: 0.5rem;
        }
        .results-header h3 {
          margin: 0;
          font-size: 1rem;
          font-weight: 500;
        }
        .results-count {
          color: var(--demo-muted);
          font-size: 0.9rem;
        }
        .results-list {
          display: flex;
          flex-direction: column;
          gap: 0.5rem;
        }
        .result-item {
          padding: 0.5rem;
          background: #f8f8f8;
          border-radius: 4px;
          font-size: 0.85rem;
        }
        .result-item mark {
          background: #fffac8;
          padding: 0 0.1rem;
        }
        .no-match {
          margin-top: 1rem;
          text-align: center;
          padding: 2rem;
          color: var(--demo-muted);
        }
        .no-match-icon {
          font-size: 2rem;
          margin-bottom: 0.5rem;
        }
        .demo-explanation {
          margin-top: 1.5rem;
          padding-top: 1rem;
          border-top: 1px solid var(--demo-border);
          font-size: 0.9rem;
          color: var(--demo-muted);
        }
        .demo-explanation p {
          margin: 0 0 0.5rem 0;
        }
        .demo-explanation .note {
          font-size: 0.8rem;
          color: #888;
        }
        html[lang="tr"] [lang="en"],
        html[lang="en"] [lang="tr"] {
          display: none !important;
        }
        @media (max-width: 640px) {
          .demo-container {
            padding: 1rem;
          }
          .demo-controls {
            flex-direction: column;
            gap: 1rem;
          }
          .search-section {
            width: 100%;
          }
        }
      `}</style>
    </div>
  );
}