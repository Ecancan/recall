
import React, { useState, useEffect } from 'react';
import LanguageToggle from './components/LanguageToggle';
import './original-astro.css';
import './original-global.js';
import './original-demo.js';

const App = () => {
  // Demo state
  const [mode, setMode] = useState('full');
  const [search, setSearch] = useState('');
  const notes = [
    { id: 1, content: 'First note', tags: ['sample'] },
    { id: 2, content: 'Second note', tags: ['test'] }
  ];
  const compactNotes = ['Note one', 'Note two'];

  return (
    <div className="demo-content">
      <div className="demo-header">
        <h2 className="demo-title" lang="tr">Etkileşimli örnek</h2>
        <h2 className="demo-title" lang="en">Interactive example</h2>
      </div>
      <div className="demo-controls">
        <div className="mode-selector">
          <span className="control-label">
            <span lang="en">View mode:</span>
          </span>
          <div className="button-group">
            <button id="btn-full" className="mode-btn" onClick={() => setMode('full')}>
              <span lang="en">Full view</span>
            </button>
            <button id="btn-compact" className="mode-btn" onClick={() => setMode('compact')}>
              <span lang="en">Compact</span>
            </button>
            <button id="btn-note" className="mode-btn" onClick={() => setMode('note')}>
              <span lang="en">Note</span>
            </button>
          </div>
        </div>
        <div className="search-box">
          <input
            type="text"
            placeholder="Search notes"
            value={search}
            onChange={(e) => setSearch(e.target.value)}
          />
        </div>
      </div>
      <div className="demo-panels">
        <div id="full-content" className={mode === 'full' ? 'active' : ''}>
          Full content panel
        </div>
        <div id="compact-content" className={mode === 'compact' ? 'active' : ''}>
          Compact panel
        </div>
        <div id="note-content" className={mode === 'note' ? 'active' : ''}>
          Note panel
        </div>
      </div>
      <LanguageToggle />
    </div>
  );
};

export default App;