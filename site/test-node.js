
const fs = require('fs');
const vm = require('vm');
const script = fs.readFileSync('./dist/index-debug.js', 'utf8');
try {
  // Provide minimal globals
  const context = {
    console,
    document: {
      createElement: () => ({ style: {}, textContent: '' }),
      head: { appendChild: () => {} }
    },
    window: {},
    React: {},
    ReactDOM: {},
    global: {}
  };
  vm.createContext(context);
  vm.runInContext(script, context);
  console.log('Script executed without error');
} catch (e) {
  console.error('Script error:', e.message);
  console.error(e.stack);
}
