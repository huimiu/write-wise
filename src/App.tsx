import { useState, useEffect } from 'react';
import { invoke } from '@tauri-apps/api/core';

interface Settings {
  endpoint: string;
  model: string;
  api_key: string;
  system_prompt: string;
}

function App() {
  const [settings, setSettings] = useState<Settings>({
    endpoint: '',
    model: '',
    api_key: '',
    system_prompt:
      'You are a writing assistant. Rewrite the following text to improve clarity, grammar, and style while preserving the original meaning. Return only the rewritten text without any explanation.',
  });
  const [monitoring, setMonitoring] = useState(true);
  const [saving, setSaving] = useState(false);
  const [message, setMessage] = useState('');

  useEffect(() => {
    invoke<Settings>('load_settings').then((s) => {
      if (s.endpoint || s.model || s.api_key) {
        setSettings(s);
      }
    });
    invoke<boolean>('get_monitoring_status').then(setMonitoring);
  }, []);

  const handleSave = async () => {
    setSaving(true);
    setMessage('');
    try {
      await invoke('save_settings', { settings });
      setMessage('Settings saved successfully!');
    } catch (e) {
      setMessage(`Error: ${e}`);
    } finally {
      setSaving(false);
      setTimeout(() => setMessage(''), 3000);
    }
  };

  const handleToggle = async () => {
    const newState = !monitoring;
    await invoke('toggle_monitoring', { enabled: newState });
    setMonitoring(newState);
  };

  return (
    <div className='container'>
      <header>
        <h1>✍️ WriteWise</h1>
        <p className='subtitle'>AI-powered text rewriting assistant</p>
      </header>

      <div className='status-bar'>
        <span className={`status-dot ${monitoring ? 'active' : 'inactive'}`} />
        <span>Monitoring: {monitoring ? 'Active' : 'Paused'}</span>
        <button className='toggle-btn' onClick={handleToggle}>
          {monitoring ? 'Pause' : 'Resume'}
        </button>
      </div>

      <section className='settings-section'>
        <h2>Azure OpenAI Settings</h2>

        <div className='field'>
          <label htmlFor='endpoint'>Endpoint URL</label>
          <input
            id='endpoint'
            type='url'
            placeholder='https://your-resource.openai.azure.com'
            value={settings.endpoint}
            onChange={(e) =>
              setSettings({ ...settings, endpoint: e.target.value })
            }
          />
        </div>

        <div className='field'>
          <label htmlFor='model'>Deployment Name</label>
          <input
            id='model'
            type='text'
            placeholder='gpt-4o'
            value={settings.model}
            onChange={(e) =>
              setSettings({ ...settings, model: e.target.value })
            }
          />
        </div>

        <div className='field'>
          <label htmlFor='apikey'>API Key</label>
          <input
            id='apikey'
            type='password'
            placeholder='Enter your API key'
            value={settings.api_key}
            onChange={(e) =>
              setSettings({ ...settings, api_key: e.target.value })
            }
          />
        </div>

        <div className='field'>
          <label htmlFor='prompt'>System Prompt</label>
          <textarea
            id='prompt'
            rows={4}
            placeholder='Instructions for the AI rewriter...'
            value={settings.system_prompt}
            onChange={(e) =>
              setSettings({ ...settings, system_prompt: e.target.value })
            }
          />
        </div>

        <button className='save-btn' onClick={handleSave} disabled={saving}>
          {saving ? 'Saving...' : 'Save Settings'}
        </button>

        {message && (
          <p
            className={`message ${message.startsWith('Error') ? 'error' : 'success'}`}
          >
            {message}
          </p>
        )}
      </section>

      <section className='help-section'>
        <h2>How to Use</h2>
        <ol>
          <li>Configure your Azure OpenAI settings above and save.</li>
          <li>
            Grant <strong>Accessibility</strong> permission when prompted
            (macOS).
          </li>
          <li>Type in any text field across your system.</li>
          <li>
            Press <kbd>Space</kbd> three times quickly to trigger rewriting.
          </li>
          <li>
            The text will be automatically selected, sent to AI, and replaced.
          </li>
        </ol>
      </section>
    </div>
  );
}

export default App;
