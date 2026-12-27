local function run()
  dofile('clients/nvim.lua')
  for _, case in ipairs({
    {'demo.amos.txt','Score=1','Score=','Bonus=2','Bonus'},
    {'demo.asm','start: nop','start: ld a,(','finish: nop','finish'}
  }) do
    local file = vim.fn.tempname() .. case[1]
    vim.fn.writefile({case[2]}, file)
    vim.cmd.edit(vim.fn.fnameescape(file))
    local buf = vim.api.nvim_get_current_buf()
    local function clients() return vim.lsp.get_clients({bufnr=buf, name='lang198x'}) end
    assert(vim.wait(10000, function() return #clients()==1 and clients()[1].initialized end), 'client startup')
    local function change(text) vim.api.nvim_buf_set_lines(buf,0,-1,false,{text}) end
    change(case[3])
    assert(vim.wait(5000,function() return #vim.diagnostic.get(buf)>0 end), 'missing diagnostic')
    change(case[4])
    assert(vim.wait(5000,function() return #vim.diagnostic.get(buf)==0 end), 'stale diagnostic')
    local response = clients()[1]:request_sync('textDocument/documentSymbol',
      {textDocument=vim.lsp.util.make_text_document_params(buf)},5000,buf)
    assert(response.result[1].name==case[5], 'wrong outline')
    assert(vim.bo[buf].modified and vim.fn.readfile(file)[1]==case[2])
    print(case[1] .. ' unsaved repair and outline passed')
    vim.cmd('bwipeout!')
    vim.fn.delete(file)
  end
end
local ok, err = pcall(run)
if not ok then print(err) vim.cmd('cquit 1') end
vim.cmd('qa!')
