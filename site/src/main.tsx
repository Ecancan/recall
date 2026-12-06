import React from 'react';
import ReactDOM from 'react-dom/client';
import App from './App';

document.addEventListener('DOMContentLoaded', () => {
  const demoEl = document.getElementById('demo');
  if (demoEl) {
    console.log('Mounting React to demo');
    ReactDOM.createRoot(demoEl).render(<App />);
  } else {
    console.error('Demo container not found');
  }
});