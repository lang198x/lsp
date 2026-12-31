local function run()
  dofile('clients/nvim.lua')
  for _, case in ipairs({
    {'demo.amos.txt','Score=1','Score=','Bonus=2:Print Bonus','Bonus','Print','Ink 1,Bon'},
    {'demo.asm','start: nop','start: ld a,(','finish: ld a,1','finish','ld',' ld hl,fin'},
    {'demo.ca65','start: lda #1','start: lda #','finish: lda #2','finish','lda',' lda fin'},
    {'demo.ab3','.start:NPrint 1','.start:NPrint (','.finish:NPrint 2','finish','NPrint','Goto fin'}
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
    local column = case[4]:find(case[6],1,true)-1
    local hit = clients()[1]:request_sync('textDocument/hover',
      {textDocument=vim.lsp.util.make_text_document_params(buf),position={line=0,character=column}},5000,buf)
    assert(hit.result.range.start.character==column and hit.result.contents.value:find('Source:'), 'wrong hover')
    vim.api.nvim_buf_set_lines(buf,-1,-1,false,{case[7]})
    local function ask(method)
      return clients()[1]:request_sync('textDocument/' .. method,
        {textDocument=vim.lsp.util.make_text_document_params(buf),position={line=1,character=#case[7]}},5000,buf).result
    end
    local item
    for _, found in ipairs(ask('completion').items) do
      if found.label==case[5] then item = found end
    end
    assert(item and item.textEdit.range.start.character==#case[7]-3, 'wrong completion')
    local wanted = ({
      ['demo.amos.txt'] = {'Ink number', 1}, ['demo.asm'] = {'LD BC', 1}, ['demo.ca65'] = {'LDA address', 0}
    })[case[1]]
    if wanted then
      local help = ask('signatureHelp')
      local form = help.signatures[help.activeSignature+1]
      assert(vim.startswith(form.label, wanted[1]) and help.activeParameter==wanted[2] and #form.parameters>wanted[2], 'wrong signature')
    end
    print(case[1] .. ' completion passed')
    assert(vim.bo[buf].modified and vim.fn.readfile(file)[1]==case[2])
    print(case[1] .. ' unsaved repair, outline and hover passed')
    vim.cmd('bwipeout!')
    vim.fn.delete(file)
  end
end
local ok, err = pcall(run)
if not ok then print(err) vim.cmd('cquit 1') end
vim.cmd('qa!')
