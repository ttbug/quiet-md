 
use gpui::*;

/// What a 新建 row makes.
#[derive(Clone, Copy)]
pub(crate) enum Make { Doc, Markdown, Table, Board, Folder }

/// The 新建 menu's submenus: 从模板新建, 导入.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Sub { Template, Import }

/// The 新建 menu's keyboard and its submenus (`render_create_menu`), afresh each time it opens.
#[derive(Default)]
pub(crate) struct CreateNav {
    /// The submenu open.
    pub(crate) sub: Option<Sub>,
    /// The keyboard's row in the menu (the last two are 从模板新建 and 导入), and in the submenu.
    pub(crate) sel: Option<usize>,
    pub(crate) sub_sel: Option<usize>,
    /// Where the 从模板新建 and 导入 rows and the submenu were last painted.
    pub(crate) row: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    pub(crate) template_row: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    pub(crate) sub_bounds: std::rc::Rc<std::cell::Cell<Option<Bounds<Pixels>>>>,
    /// The menu has the keys while it is open (Radix focuses `DropdownMenuContent`), then hands them back.
    pub(crate) focus: Option<FocusHandle>,
    pub(crate) back: Option<FocusHandle>,
}

/// Where a breadcrumb goes: the default page (None), or a page or folder by id.
pub(crate) type Crumb = (String, Option<String>);
