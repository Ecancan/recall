import React, { useState, useEffect } from 'react';
import './Demo.css';

const DEMO_DATA = {
  full: `# Meeting Notes - Product Sync

## Date: 2024-01-15
## Participants: Alice (PM), Bob (Eng), Charlie (Design)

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
- [ ] Charlie: Create high-fidelity prototypes for user testing

### Technical Details
The new authentication layer needs to support OAuth2.0 and SAML 2.0.
Performance benchmarks show average response time should be under 200ms
for 95th percentile. Database migration scheduled for next sprint requires
downtime window of 2 hours.

### Next Steps
Schedule follow-up meeting in two weeks to review prototype feedback
and adjust roadmap accordingly.`,
  compact: `Product Sync meeting:
• Launch moved to Mar 10
• Prioritize user feedback over analytics
• 15% sprint for tech debt

Actions:
• Alice: user research by Fri
• Bob: architecture diagrams
• Charlie: prototypes

Tech: OAuth2+SAML auth, <200ms response`
};

const ReactDemo: React.FC = () => {
  const [mode, setMode] = useState<'full' | 'compact'>('compact');
  const [search, setSearch] = useState('');
  const [matches, setMatches] = useState<Array<{text: string; index: number}>>([]);
  const [noMatch, setNoMatch] = useState(false);

  const fullLen = DEMO_DATA.full.length;
  const compactLen = DEMO_DATA.compact.length;
  const percent = Math.round((1 - compactLen / fullLen) * 100);
  const activeContent = mode === 'full' ? DEMO_DATA.full : DEMO_DATA.compact;

  const highlightMatches = (text: string, query: string): string => {
    const regex = new RegExp(`(${query})`, 'gi');
    return text.replace(regex, '<mark class="result-match">$1</mark>');
  };

  const performSearch = (query: string) => {
    if (!query.trim()) {
      setMatches([]);
      setNoMatch(false);
      return;
    }
    const pattern = new RegExp(query, 'gi');
    const content = mode === 'full' ? DEMO_DATA.full : DEMO_DATA.compact;
    const found = [...content.matchAll(pattern)].map(m => ({
      text: content.substring(Math.max(0, m.index - 20), Math.min(content.length, m.index + m[0].length + 20)),
      index: m.index!
    }));
    if (found.length > 0) {
      setMatches(found);
      setNoMatch(false);
    } else {
      setMatches([]);
      setNoMatch(true);
    }
  };

  const clearSearch = () => {
    setSearch('');
    setMatches([]);
    setNoMatch(false);
  };

  useEffect(() => {
    if (search.trim()) {
      performSearch(search);
    } else {
      clearSearch();
    }
  }, [mode, search]);

  return (
    <div className="demo-container" id="demo">
      <header className="demo-header">
        <h1 className="demo-title">Recall context selection</h1>
        <p className="demo-subtitle">
          Local notes pass through SQLite FTS5. Only selected sentences are sent as context to an AI tool.
        </p>
      </header>

      <div className="demo-controls">
        <div className="mode-selector">
          <span className="control-label">Select format</span>
          <div className="button-group">
            <button
              className={`mode-btn ${mode === 'full' ? 'active' : ''}`}
              onClick={() => setMode('full')}
              id="btn-full">
              Full note
            </button>
            <button
              className={`mode-btn ${mode === 'compact' ? 'active' : ''}`}
              onClick={() => setMode('compact')}
              id="btn-compact">
              Compact summary
            </button>
          </div>
        </div>

        <div className="search-section">
          <div className="search-input-wrapper">
            <label htmlFor="search-input">Search inside</label>
            <input
              type="text"
              id="search-input"
              className="search-input"
              placeholder="Keyword or phrase"
              value={search}
              onChange={(e) => setSearch(e.target.value)}
            />
            {search.trim() && (
              <button className="clear-search" id="clear-search" onClick={clearSearch}>
                Clear search
              </button>
            )}
          </div>
        </div>
      </div>

      <div className="demo-content">
        <div className="content-header">
          <h2>{mode === 'full' ? 'Full Meeting Note' : 'Compact Summary'}</h2>
          <div className="content-metrics">
            <span id="char-count">{mode === 'full' ? fullLen : compactLen}</span> characters,
            <span id="reduction-percent"> {mode === 'full' ? '0%' : `${percent}%`}</span> reduction
          </div>
        </div>

        <div className={`full-content ${mode === 'full' ? 'active' : ''}`} id="full-content">
          <pre className="content-area" id="full-text"
            dangerouslySetInnerHTML={{ __html: highlightMatches(DEMO_DATA.full, search) }} />
        </div>
        <div className={`compact-content ${mode === 'compact' ? 'active' : ''}`} id="compact-content">
          <pre className="content-area" id="compact-text"
            dangerouslySetInnerHTML={{ __html: highlightMatches(DEMO_DATA.compact, search) }} />
        </div>

        {matches.length > 0 && (
          <div className="search-results">
            <div className="results-header">
              <h3>Matches</h3>
              <div className="results-count" id="results-count">{matches.length} match{matches.length !== 1 ? 'es' : ''}</div>
            </div>
            <div className="results-list" id="results-list">
              {matches.map((match, idx) => (
                <div key={idx} className="result-item"
                  dangerouslySetInnerHTML={{ __html: `...${highlightMatches(match.text, search)}...` }} />
              ))}
            </div>
          </div>
        )}

        {noMatch && (
          <div className="no-match" id="no-match">
            <h3>No matches found</h3>
            <p>The search term doesn’t appear in this {mode} version.</p>
          </div>
        )}
      </div>
    </div>
  );
};

export default ReactDemo;