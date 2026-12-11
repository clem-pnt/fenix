use std::any::Any;

use gpui::{AnyElement, Context, Window};

pub trait ModalView<H: 'static>: Any {
    fn prepare(&mut self, _window: &mut Window, _cx: &mut Context<H>) {}
    fn render(&self, app: &H, cx: &mut Context<H>) -> AnyElement;
    fn state(&mut self) -> Option<&mut dyn Any> {
        None
    }
}

pub trait ViewHost: Sized + 'static {
    fn open_view(view: Box<dyn ModalView<Self>>, window: Option<&mut Window>);
}

pub fn open<H: ViewHost>(view: impl ModalView<H>, window: Option<&mut Window>) {
    H::open_view(Box::new(view), window);
}

type Prep<H, S> = fn(&mut S, &mut Window, &mut Context<H>);

pub struct Simple<H: 'static, S: 'static, R> {
    state: S,
    render: R,
    prepare: Option<Prep<H, S>>,
    exposed: bool,
}

impl<H: 'static, S: 'static, R: Fn(&H, &S, &mut Context<H>) -> AnyElement + 'static>
    Simple<H, S, R>
{
    pub fn new(state: S, render: R) -> Self {
        Self {
            state,
            render,
            prepare: None,
            exposed: false,
        }
    }

    pub fn exposed(mut self) -> Self {
        self.exposed = true;
        self
    }

    pub fn prepared(mut self, prepare: Prep<H, S>) -> Self {
        self.prepare = Some(prepare);
        self
    }

    pub fn open(self, window: Option<&mut Window>)
    where
        H: ViewHost,
    {
        open(self, window);
    }
}

impl<H: 'static, S: 'static, R: Fn(&H, &S, &mut Context<H>) -> AnyElement + 'static> ModalView<H>
    for Simple<H, S, R>
{
    fn prepare(&mut self, window: &mut Window, cx: &mut Context<H>) {
        if let Some(p) = self.prepare {
            p(&mut self.state, window, cx);
        }
    }

    fn render(&self, app: &H, cx: &mut Context<H>) -> AnyElement {
        (self.render)(app, &self.state, cx)
    }

    fn state(&mut self) -> Option<&mut dyn Any> {
        if self.exposed {
            Some(&mut self.state)
        } else {
            None
        }
    }
}
