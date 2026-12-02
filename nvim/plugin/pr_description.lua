-- PR descriptions: plain text wrapped to 79 columns, without a trailing newline.
--
-- gh opens the body of `gh pr create`/`gh pr edit`/`gh pr comment` in a temp
-- file like /tmp/2067005678.md. Such buffers become plain text, are wrapped
-- at 79 columns, and are written without the final newline. :PrDescription
-- [number] opens the description of a PR (default: the PR of the current
-- branch) in such a buffer and `:w` saves it with `gh pr edit`. :PrWrap re-wraps the whole buffer (or a
-- range) with `pr-wrap` when it is installed, else with `gq`; with `pr-wrap`
-- installed `gq` uses it too, and :PrCheck lists long lines and markdown.

local width = 79
local group = vim.api.nvim_create_augroup("pr_description", { clear = true })

local function has_pr_wrap()
  return vim.fn.executable("pr-wrap") == 1
end

local function setup(buf)
  vim.bo[buf].filetype = "text"
  vim.bo[buf].textwidth = width
  vim.bo[buf].formatoptions = "tqn"
  -- List items ("- ", "* ", "1. ") wrap with a hanging indent.
  vim.bo[buf].formatlistpat = [[^\s*\(\d\+[.)]\|[-*]\)\s\+]]
  vim.bo[buf].autoindent = true
  vim.bo[buf].fixendofline = false
  vim.bo[buf].endofline = false
  if has_pr_wrap() then
    vim.bo[buf].formatprg = "pr-wrap -w " .. width
  end
  vim.api.nvim_buf_call(buf, function()
    vim.wo.colorcolumn = "+1"
    vim.wo.spell = true
  end)
  vim.b[buf].pr_description = true
end

vim.api.nvim_create_autocmd({ "BufNewFile", "BufRead" }, {
  group = group,
  pattern = { "/tmp/[0-9]*.md", (vim.env.TMPDIR or "/tmp") .. "/[0-9]*.md" },
  callback = function(args)
    setup(args.buf)
  end,
})

-- Lines of a PR description without the trailing blank lines.
local function trimmed_lines(buf)
  local lines = vim.api.nvim_buf_get_lines(buf, 0, -1, false)
  local last = #lines
  while last > 1 and lines[last]:match("^%s*$") do
    last = last - 1
  end
  return vim.list_slice(lines, 1, last)
end

-- Trailing blank lines would end the description with newlines.
vim.api.nvim_create_autocmd("BufWritePre", {
  group = group,
  callback = function(args)
    if not vim.b[args.buf].pr_description then
      return
    end
    local lines = trimmed_lines(args.buf)
    if #lines < vim.api.nvim_buf_line_count(args.buf) then
      vim.api.nvim_buf_set_lines(args.buf, #lines, -1, false, {})
    end
  end,
})

-- Save the buffer back to the PR it was loaded from.
local function save_description(buf)
  local pr = vim.b[buf].pr_number
  local body = table.concat(trimmed_lines(buf), "\n")
  local result = vim
    .system({ "gh", "pr", "edit", tostring(pr), "--body-file", "-" }, { cwd = vim.b[buf].pr_cwd, stdin = body })
    :wait()
  if result.code ~= 0 then
    vim.notify("gh pr edit failed: " .. vim.trim(result.stderr or ""), vim.log.levels.ERROR)
    return
  end
  vim.bo[buf].modified = false
  vim.notify(string.format("Updated the description of PR #%d", pr))
end

-- :PrDescription [number] opens the description of the given PR, or of the PR
-- of the current branch, and `:w` saves it with `gh pr edit`.
vim.api.nvim_create_user_command("PrDescription", function(opts)
  local cwd = vim.fn.getcwd()
  local cmd = { "gh", "pr", "view", "--json", "number,body" }
  if opts.args ~= "" then
    table.insert(cmd, 4, opts.args)
  end
  local result = vim.system(cmd, { cwd = cwd, text = true }):wait()
  if result.code ~= 0 then
    vim.notify("gh pr view failed: " .. vim.trim(result.stderr or ""), vim.log.levels.ERROR)
    return
  end
  local pr = vim.json.decode(result.stdout)

  local name = string.format("pr://%d", pr.number)
  local existing = vim.fn.bufnr("^" .. name .. "$")
  if existing ~= -1 then
    vim.cmd.buffer(existing)
    return
  end

  local buf = vim.api.nvim_create_buf(true, false)
  vim.api.nvim_buf_set_name(buf, name)
  vim.bo[buf].buftype = "acwrite"
  vim.b[buf].pr_number = pr.number
  vim.b[buf].pr_cwd = cwd
  local body = (pr.body or ""):gsub("\r\n", "\n")
  vim.api.nvim_buf_set_lines(buf, 0, -1, false, vim.split(body, "\n", { plain = true }))
  vim.bo[buf].modified = false
  vim.api.nvim_set_current_buf(buf)
  setup(buf)
  vim.api.nvim_create_autocmd("BufWriteCmd", {
    group = group,
    buffer = buf,
    callback = function(args)
      save_description(args.buf)
    end,
  })
end, { nargs = "?", desc = "Edit the description of a PR (default: the PR of the current branch)" })

vim.api.nvim_create_user_command("PrWrap", function(opts)
  local view = vim.fn.winsaveview()
  if has_pr_wrap() then
    vim.cmd(string.format("silent %d,%d!pr-wrap -w %d", opts.line1, opts.line2, width))
  else
    local textwidth = vim.bo.textwidth
    vim.bo.textwidth = width
    vim.cmd(string.format("silent normal! %dGgq%dG", opts.line1, opts.line2))
    vim.bo.textwidth = textwidth
  end
  vim.fn.winrestview(view)
end, { range = "%", desc = "Wrap the PR description to 79 columns" })

vim.api.nvim_create_user_command("PrCheck", function()
  if not has_pr_wrap() then
    vim.notify("pr-wrap is not installed", vim.log.levels.WARN)
    return
  end
  local text = table.concat(vim.api.nvim_buf_get_lines(0, 0, -1, false), "\n")
  local result = vim.system({ "pr-wrap", "--check", "-w", tostring(width) }, { stdin = text }):wait()
  local items = {}
  for line in (result.stderr or ""):gmatch("[^\n]+") do
    local lnum, message = line:match("^<stdin>:(%d+): (.*)$")
    table.insert(items, {
      bufnr = vim.api.nvim_get_current_buf(),
      lnum = tonumber(lnum) or 1,
      text = message or line:gsub("^<stdin>:", ""),
    })
  end
  vim.fn.setqflist({}, "r", { title = "PrCheck", items = items })
  if #items == 0 then
    vim.notify("PR description OK")
  else
    vim.cmd("copen")
  end
end, { desc = "List long lines and markdown in the PR description" })
