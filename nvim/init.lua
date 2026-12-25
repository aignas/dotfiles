if vim.env.XDG_CONFIG_HOME == nil then
    vim.env.XDG_CONFIG_HOME = vim.env.HOME .. '/.config'
end
if vim.env.XDG_DATA_HOME == nil then
    vim.env.XDG_DATA_HOME = vim.env.HOME .. '/.local/share'
end

require("lazy").setup(
    {
        {
            'GCBallesteros/jupytext.nvim',
            config= true,
        };
        'hrsh7th/cmp-buffer';
        'hrsh7th/cmp-cmdline';
        'jpalardy/vim-slime';
        'hrsh7th/cmp-nvim-lsp';
        'hrsh7th/cmp-path';
        'hrsh7th/nvim-cmp';
        'hrsh7th/vim-vsnip';
        'hrsh7th/vim-vsnip-integ';
        'lervag/lists.vim';
        'lervag/wiki.vim';
        'mfussenegger/nvim-lint';
        'neovim/nvim-lspconfig';
        { 'nvim-telescope/telescope.nvim',
          dependencies = {'nvim-lua/plenary.nvim'},
        };
        {
            'selimacerbas/mdkite.nvim',
            dependencies = {
                { 'selimacerbas/kitehost.nvim', version = '>=2.0.0' },
            },
            config = function()
                require('mdkite').setup({
                    instance_mode = 'takeover',
                    port = 0,
                    open_browser = true,
                    default_theme = 'dark',
                    debounce_ms = 300,
                })
            end,
        };
        'tpope/vim-abolish';
        'tpope/vim-eunuch';
        'tpope/vim-fugitive';
        'tpope/vim-repeat';
        'tpope/vim-surround';
        'tpope/vim-unimpaired';
    },
    {
          lockfile = vim.fn.stdpath("cache") .. "/lazy-lock.json", -- lockfile generated after running update.
    }
)

vim.cmd [[
imap <expr> <Tab>   vsnip#available(1)  ? '<Plug>(vsnip-expand-or-jump)' : '<Tab>'
smap <expr> <Tab>   vsnip#available(1)  ? '<Plug>(vsnip-expand-or-jump)' : '<Tab>'
imap <expr> <S-Tab> vsnip#jumpable(-1)  ? '<Plug>(vsnip-jump-prev)'      : '<S-Tab>'
smap <expr> <S-Tab> vsnip#jumpable(-1)  ? '<Plug>(vsnip-jump-prev)'      : '<S-Tab>'

let g:slime_target = "tmux"
]]

require("jupytext").setup({ style = "light" })
actions = require("telescope.actions")
require("telescope").setup {
  pickers = {
    buffers = {
      show_all_buffers = true,
      sort_mru = true,
      mappings = {
        i = {
          ["<c-d>"] = actions.delete_buffer,
        },
        n = {
          ["<c-d>"] = actions.delete_buffer,
        }
      }
    },
    live_grep = {
      mappings = {
        i = {
          ["<c-l>"] = actions.send_to_loclist,
        },
        n = {
          ["<c-l>"] = actions.send_to_loclist,
        }
      }
    }
  }
}

require('lint').linters_by_ft = {
  bzl = {'buildifier'},
  sh = {'shellcheck'},
  tf = {'tflint'},
  yaml = {'yamllint'},
}

vim.api.nvim_create_autocmd({ "BufWritePost", "TextChanged" }, {
  callback = function()
    require("lint").try_lint()
  end,
})

vim.g.completion_enable_auto_popup = 0
vim.g.completion_enable_snippet = 'vim-vsnip'

vim.g.mapleader = ','
vim.g.maplocalleader = '-'
vim.g.vsnip_snippet_dir = os.getenv("XDG_CONFIG_HOME") .. '/nvim/vsnip'

vim.g.mkdp_auto_start = 0
vim.g.mkdp_auto_close = 0
vim.g.mkdp_markdown_css = vim.env.XDG_CONFIG_HOME .. '/nvim/styles/gdocs.css'

set_leader_mappings = function(mappings, prefix)
    prefix = prefix or ""

    for key, command in pairs(mappings) do
        key = prefix .. '<Leader>' .. key

        if (type(command) == "table") then
            set_leader_mappings(command, key)
        else
            vim.api.nvim_set_keymap('n', key, command, {noremap = true})
        end
    end
end

set_leader_mappings({
    WN = '<CMD>e ~/.notes/content/index.md<CR>',
    WW = '<CMD>e ~/.work/zettel/index.md<CR>',
    ww = '<CMD>WikiJournal!<CR>',

    cd = '<CMD>lcd %:p:h<CR>',
    e = ':e %:h/',

    tF = '<CMD>Telescope find_files<CR>',
    tG = '<CMD>Telescope live_grep<CR>',
    tb = '<CMD>Telescope buffers<CR>',
    tB = '<CMD>Telescope git_branches<CR>',
    tf = '<CMD>Telescope git_files<CR>',
    ts = '<CMD>Telescope git_status<CR>',
    tg = '<CMD>Telescope grep_string<CR>',
    tq = '<CMD>Telescope quickfix<CR>',
    tl = '<CMD>Telescope loclist<CR>',
    td = '<CMD>Telescope diagnostics<CR>',
    z = '<CMD>e %:h/BUILD<CR>',
})

local remap = vim.api.nvim_set_keymap

vim.cmd [[
set termguicolors lazyredraw
set background=light
]]

vim.opt.autoindent = true
vim.opt.backspace = "eol,start,indent"
vim.opt.backup = true
vim.opt.backupcopy = "yes"
vim.opt.backupdir:remove "."
vim.opt.breakindent = true
vim.opt.diffopt:append {"internal", "algorithm:patience", "vertical"}
vim.opt.directory:remove "."
vim.opt.expandtab = true
vim.opt.fileformats = { "unix", "mac", "dos"}
vim.opt.history = 10000
vim.opt.laststatus = 3
vim.opt.linebreak = true
vim.opt.list = true
vim.opt.number = true
vim.opt.scrolloff = 5
vim.opt.shiftwidth = 4
vim.opt.showbreak = "»»"
vim.opt.spell = true
vim.opt.tabstop = 4
vim.opt.undofile = true
vim.opt.whichwrap = 'b,s,<,>'
vim.api.nvim_create_autocmd({"BufNewFile", "BufRead"}, {
    pattern = { "*.{hdl,ddl}" },
    command = [[set filetype=hive expandtab]],
})

vim.o.grepprg = [[rg --vimgrep --no-heading -S]]
vim.o.grepformat = [[%f:%l:%c:%m,%f:%l:%m]]

local function remap(key, cmd)
    vim.api.nvim_set_keymap('n', key, cmd, {noremap = true, silent = true})
end

remap('[d', '<cmd>lua vim.diagnostic.goto_prev()<CR>')
remap(']d', '<cmd>lua vim.diagnostic.goto_next()<CR>')

vim.g.tex_flavor = "latex"

vim.g.wiki_root = '~/.notes'
vim.g.wiki_journal = {
    name = 'journal',
    root = '',
    frequency = 'daily',
    date_format = {
        daily = '%Y-%m-%d',
        weekly = '%Y_w%V',
        monthly = '%Y_m%m',
    },
}
vim.g.wiki_ui_method = 'nvim'
vim.g.wiki_link_extension = '.md'
vim.g.wiki_link_target_type = 'md'
vim.g.wiki_filetypes = {'md'}
vim.g.wiki_mappings_use_defaults = 'global'
vim.g.wiki_mappings_local = {
    ['<plug>(wiki-graph-find-backlinks)'] = '<leader>wb',
    ['<plug>(wiki-graph-check-links)'] = '<leader>wlc',
    ['<plug>(wiki-graph-in)'] = '<leader>wg',
    ['<plug>(wiki-graph-out)'] = '<leader>wG',
    -- ['<plug>(wiki-link-next)'] = '<tab>',
    -- ['<plug>(wiki-link-prev)'] = '<s-tab>',
    ['<plug>(wiki-link-show)'] = '<leader>wll',
    ['<plug>(wiki-link-extract-header)'] = '<leader>wlh',
    ['<plug>(wiki-link-follow)'] = '<cr>',
    ['<plug>(wiki-link-follow-split)'] = '<c-w><cr>',
    ['<plug>(wiki-link-follow-tab)'] = '<c-w>u',
    ['<plug>(wiki-link-return)'] = '<bs>',
    ['<plug>(wiki-link-transform)'] = '<leader>wf',
    ['<plug>(wiki-link-transform-operator)'] = 'gl',
    ['<plug>(wiki-page-delete)'] = '<leader>wd',
    ['<plug>(wiki-page-rename)'] = '<leader>wr',
    ['<plug>(wiki-page-toc)'] = '<leader>wt',
    ['<plug>(wiki-page-toc-local)'] = '<leader>wT',
    ['<plug>(wiki-export)'] = '<leader>wp',
    ['x_<plug>(wiki-export)'] = '<leader>wp',
    ['<plug>(wiki-tag-list)'] = '<leader>wsl',
    ['<plug>(wiki-tag-reload)'] = '<leader>wsr',
    ['<plug>(wiki-tag-search)'] = '<leader>wss',
    ['<plug>(wiki-tag-rename)'] = '<leader>wsn',
    ['x_<plug>(wiki-link-transform-visual)'] = '<cr>',
    ['o_<plug>(wiki-au)'] = 'au',
    ['x_<plug>(wiki-au)'] = 'au',
    ['o_<plug>(wiki-iu)'] = 'iu',
    ['x_<plug>(wiki-iu)'] = 'iu',
    ['o_<plug>(wiki-at)'] = 'at',
    ['x_<plug>(wiki-at)'] = 'at',
    ['o_<plug>(wiki-it)'] = 'it',
    ['x_<plug>(wiki-it)'] = 'it',
}
vim.g.wiki_mappings_local_journal = {
    ['<plug>(wiki-journal-prev)'] = '[w',
    ['<plug>(wiki-journal-next)'] = ']w',
    ['<plug>(wiki-journal-copy-tonext)'] = '<leader><c-n>',
    ['<plug>(wiki-journal-toweek)'] = '<leader>wu',
    ['<plug>(wiki-journal-tomonth)'] = '<leader>wm',
}
vim.g.neovide_cursor_animation_length = 0.01
vim.g.neovide_refresh_rate_idle = 5
vim.g.wiki_link_creation = {
    md = {
        link_type = 'md',
        url_extension = '.md',
        url_transform = function(x)
            return "content/" .. vim.fn.substitute(x, '\\[\\s\\]\\+', '-', 'g')
        end
    },
    ['_'] = {
        link_type = 'md',
        url_extension = '.md',
        url_transform = function(x)
            return "unknown link type"
        end
    },
}

vim.g.lists_filetypes = {'md'}

-- Completion
local cmp = require'cmp'

-- Global setup.
cmp.setup({
  snippet = {
    expand = function(args)
      vim.fn["vsnip#anonymous"](args.body)
    end,
  },
  window = {
    -- completion = cmp.config.window.bordered(),
    -- documentation = cmp.config.window.bordered(),
  },
  mapping = cmp.mapping.preset.insert({
    ['<C-d>'] = cmp.mapping.scroll_docs(-4),
    ['<C-f>'] = cmp.mapping.scroll_docs(4),
    ['<C-Space>'] = cmp.mapping.complete(),
    ['<CR>'] = cmp.mapping.confirm({ select = true }),
  }),
  sources = cmp.config.sources({
    { name = 'nvim_lsp' },
    { name = 'vsnip' },
  }, {
    { name = 'buffer' },
  })
})

-- LSP setup

vim.api.nvim_create_autocmd('LspAttach', {
  group = vim.api.nvim_create_augroup('UserLspConfig', {}),
  callback = function(ev)
    -- Buffer local mappings.
    -- See `:help vim.lsp.*` for documentation on any of the below functions
    local opts = { buffer = ev.buf }
    vim.keymap.set('n', 'gD', vim.lsp.buf.declaration, opts)
    vim.keymap.set('n', 'gd', vim.lsp.buf.definition, opts)
    vim.keymap.set('n', 'K', vim.lsp.buf.hover, opts)
    vim.keymap.set('n', 'gi', vim.lsp.buf.implementation, opts)
    vim.keymap.set('n', '<C-k>', vim.lsp.buf.signature_help, opts)
    vim.keymap.set('n', '<space>wa', vim.lsp.buf.add_workspace_folder, opts)
    vim.keymap.set('n', '<space>wr', vim.lsp.buf.remove_workspace_folder, opts)
    vim.keymap.set('n', '<space>wl', function()
      print(vim.inspect(vim.lsp.buf.list_workspace_folders()))
    end, opts)
    vim.keymap.set('n', '<space>D', vim.lsp.buf.type_definition, opts)
    vim.keymap.set('n', '<space>rn', vim.lsp.buf.rename, opts)
    vim.keymap.set({ 'n', 'v' }, '<space>ca', vim.lsp.buf.code_action, opts)
    vim.keymap.set('n', 'gr', vim.lsp.buf.references, opts)
    vim.keymap.set('n', '<space>f', function()
      vim.lsp.buf.format { async = true }
    end, opts)
  end,
})
on_attach = function(client, bufnr)
  if client.name == 'ruff' then
    -- Disable hover in favor of basedpyright
    client.server_capabilities.hoverProvider = false
  end
end
local capabilities = require('cmp_nvim_lsp').default_capabilities()

vim.lsp.config('*', { capabilities = capabilities })

-- vue_ls needs ts_ls to load the Vue TypeScript plugin, which ships with the
-- vue-language-server package from nix.
local vue_ls = vim.fn.exepath('vue-language-server')
local vue_plugin = vue_ls ~= '' and vim.fs.joinpath(
    vim.fs.dirname(vim.fs.dirname(vim.uv.fs_realpath(vue_ls))),
    'lib/language-tools/packages/language-server'
) or nil
vim.lsp.config.ts_ls = {
    init_options = {
        plugins = vue_plugin and {
            {
                name = "@vue/typescript-plugin",
                location = vue_plugin,
                languages = {"javascript", "typescript", "vue"},
            },
        } or {},
    },
    filetypes = {
        "javascript",
        "typescript",
        "vue",
    }
}
vim.lsp.config.ruff = {
  on_attach = on_attach,
  init_options = {
    settings = {
      -- Any extra CLI arguments for `ruff` go here.
      args = {},
    }
  }
}
vim.lsp.config.rust_analyzer = {
  -- Server-specific settings. See `:help vim.lsp.config`
  settings = {
    ['rust-analyzer'] = {},
  },
}

-- Language servers installed with nix (see nix/common.nix, nix/nvim.nix and
-- the per-machine modules), keyed by the nvim-lspconfig name, with the
-- executables they need. Only the ones that are all on the PATH are enabled,
-- as the machines differ.
local servers = {
    buf_ls = { 'buf' },
    -- The nvim-lspconfig root detection runs `go env`.
    gopls = { 'gopls', 'go' },
    basedpyright = { 'basedpyright-langserver' },
    pyrefly = { 'pyrefly' },
    ruff = { 'ruff' },
    -- The nvim-lspconfig root detection runs `cargo metadata`.
    rust_analyzer = { 'rust-analyzer', 'cargo' },
    starpls = { 'starpls' },
    ts_ls = { 'typescript-language-server' },
    vue_ls = { 'vue-language-server' },
    yamlls = { 'yaml-language-server' },
}
for name, exes in pairs(servers) do
    local found = vim.iter(exes):all(function(exe)
        return vim.fn.executable(exe) == 1
    end)
    if found then
        vim.lsp.enable(name)
    end
end

for rc in string.gmatch(vim.env.EXTRA_NVIMRC or '', '[^:]+') do
    vim.cmd('exec "source' .. rc .. '"')
end
