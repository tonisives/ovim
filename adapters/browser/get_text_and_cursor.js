// Get the focused editor's text and cursor position in one call.
(function () {
  var result = { text: "", cursor: null, found: false };

  function deepActiveElement(element) {
    if (element && element.shadowRoot && element.shadowRoot.activeElement) {
      return deepActiveElement(element.shadowRoot.activeElement);
    }
    return element;
  }

  function cursorFromPrefix(prefix) {
    var lines = prefix.split(String.fromCharCode(10));
    return { line: lines.length - 1, column: lines[lines.length - 1].length };
  }

  function selectionPrefix(element) {
    var selection = window.getSelection();
    if (!selection || !selection.rangeCount) return null;
    var range = selection.getRangeAt(0);
    if (!element.contains(range.startContainer)) return null;
    var prefix = range.cloneRange();
    prefix.selectNodeContents(element);
    prefix.setEnd(range.startContainer, range.startOffset);
    return prefix.toString();
  }

  var active = deepActiveElement(document.activeElement);
  if (active && (active.tagName === "INPUT" || active.tagName === "TEXTAREA")) {
    result.found = true;
    result.text = active.value || "";
    if (typeof active.selectionStart === "number") {
      result.cursor = cursorFromPrefix(result.text.slice(0, active.selectionStart));
    }
    return JSON.stringify(result);
  }

  // CodeMirror's contenteditable adds an extra line break for each empty line.
  var content = active && active.closest(".cm-editor .cm-content");
  if (content) {
    // Only the viewport is rendered. Prefer the document on both current and older CM6.
    var view = content.cmTile?.view || content.cmView?.view ||
      content.closest(".cm-editor").cmView;
    if (view?.state?.doc) {
      var doc = view.state.doc;
      result.text = doc.toString();
      result.found = true;
      var head = view.state.selection.main.head;
      var line = doc.lineAt(head);
      result.cursor = {
        line: line.number - 1,
        column: new TextEncoder().encode(line.text.slice(0, head - line.from)).length,
      };
    } else if (!content.querySelector(".cm-gap, .cm-foldPlaceholder")) {
      var lines = content.querySelectorAll(".cm-line");
      result.found = lines.length > 0;
      var parts = [];
      for (var i = 0; i < lines.length; i++) {
        parts.push(lines[i].textContent);
        var prefix = selectionPrefix(lines[i]);
        if (prefix !== null) {
          result.cursor = { line: i, column: new TextEncoder().encode(prefix).length };
        }
      }
      result.text = parts.join(String.fromCharCode(10));
    }
    return JSON.stringify(result);
  }

  var editable = null;
  if (active && active.isContentEditable) {
    editable = active;
  } else if (active && active.closest) {
    editable = active.closest('[contenteditable="true"]');
  }
  if (editable) {
    result.found = true;
    result.text = editable.innerText || "";
    if ((editable.textContent || "") === "") {
      result.text = "";
    }
    var prefix = selectionPrefix(editable);
    if (prefix !== null) result.cursor = cursorFromPrefix(prefix);
  }

  return JSON.stringify(result);
})();
