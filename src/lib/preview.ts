import type { Entry, Locale, Project, WorkspaceBridge } from './contracts'
// Synthetic, in-memory fixtures ONLY. No filesystem, localStorage or network access.
const project: Project = { id: 'sample-loka', name: 'loka-site', path: '/contoh/loka-site' }
const content: Record<string, string> = {
  'README.md':
    '# Loka\n\nA small place for considered ideas.\n\n## The project\n\nLoka is a fictional studio website, used here as a\nsample workspace for the TRULEK file reader.\n\nEverything you see is synthetic data in memory.\nNo files on your device are read or changed.\n\n## Structure\n\n  src/         Application source\n  public/      Static assets\n  README.md    You are here\n\n## Principles\n\n- Start small.\n- Make space for clarity.\n- Leave things better than you found them.\n',
  'package.json':
    '{\n  "name": "loka-site",\n  "private": true,\n  "version": "0.1.0",\n  "description": "Synthetic TRULEK UI fixture"\n}\n',
  '.gitignore': 'node_modules/\ndist/\n.env\n',
  'src/App.tsx':
    'export function App() {\n  return (\n    <main>\n      <p>Independent design studio</p>\n      <h1>Ideas deserve a little room.</h1>\n    </main>\n  )\n}\n',
  'src/styles.css':
    ':root {\n  color: #e7e1d8;\n  background: #171614;\n  font-family: system-ui, sans-serif;\n}\n',
}
export function createPreviewBridge(): WorkspaceBridge {
  let opened = false
  let locale: Locale = 'id'
  return {
    environment: 'fixture',
    snapshot: async () => ({
      locale,
      projects: opened ? [project] : [],
      lastProjectId: opened ? project.id : null,
    }),
    pickWorkspace: async () => {
      opened = true
      return project
    },
    activateRecent: async (id) => {
      if (id !== project.id || !opened) throw { code: 'not_found' }
      return project
    },
    listDirectory: async (id, path) => {
      if (!opened || id !== project.id) throw { code: 'outside_workspace' }
      const rows: Record<string, Entry[]> = {
        '': [
          { name: 'public', path: 'public', kind: 'directory' },
          { name: 'src', path: 'src', kind: 'directory' },
          { name: '.gitignore', path: '.gitignore', kind: 'file' },
          { name: 'package.json', path: 'package.json', kind: 'file' },
          { name: 'README.md', path: 'README.md', kind: 'file' },
          { name: 'studio.png', path: 'studio.png', kind: 'file' },
        ],
        src: [
          { name: 'App.tsx', path: 'src/App.tsx', kind: 'file' },
          { name: 'styles.css', path: 'src/styles.css', kind: 'file' },
        ],
        public: [],
      }
      if (!(path in rows)) throw { code: 'not_found' }
      return rows[path]
    },
    readText: async (id, path) => {
      if (!opened || id !== project.id) throw { code: 'outside_workspace' }
      if (path === 'studio.png') throw { code: 'binary_file' }
      if (!(path in content)) throw { code: 'not_found' }
      return { path, content: content[path], bytes: new TextEncoder().encode(content[path]).length }
    },
    setLocale: async (value) => {
      locale = value
    },
  }
}
