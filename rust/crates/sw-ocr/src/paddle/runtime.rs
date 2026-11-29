//! The one place tract is called, so another pure-Rust runtime (rten) can replace it without touching det/rec.
//!
//! tract cannot prove that these models' feature maps line up for a symbolic height and width (their FPN
//! concatenates maps of `(h+31)/32*8` and `((h+15)/16)*4` rows), so each input shape gets its own optimised
//! plan, built on first use; at most `MAX_PLANS` are kept (least recently used goes first). Callers keep the number
//! of shapes small (detector: long side fixed, sides multiples of 32; recognizer: widths padded to buckets).

use crate::{Error, Result};
use std::path::Path;
use std::sync::{Arc, Mutex};
use tract_onnx::prelude::*;

pub(crate) trait Runtime: Send + Sync {
    /// Run the model's single input (NCHW f32) and return its first output's shape and values.
    fn run(&self, shape: &[usize], data: &[f32]) -> Result<(Vec<usize>, Vec<f32>)>;
    /// How many prepared plans are kept (bounded by `MAX_PLANS`).
    fn cached(&self) -> usize;
}

type Plan = Arc<TypedRunnableModel>;

pub(crate) struct Tract {
    name: String,
    model: InferenceModel,
    /// Least recently used first.
    plans: Mutex<Vec<(Vec<usize>, Plan)>>,
}

fn tract_err(what: &str) -> impl Fn(TractError) -> Error + '_ {
    move |e| Error::EngineUnavailable(format!("{what}: {e:?}"))
}

impl Tract {
    pub(crate) fn load(path: &Path) -> Result<Self> {
        let name = path.display().to_string();
        let model = tract_onnx::onnx()
            .with_ignore_output_shapes(true)
            .with_ignore_value_info(true)
            .model_for_path(path)
            .map_err(tract_err(&name))?;
        Ok(Tract { name, model, plans: Mutex::new(Vec::new()) })
    }

    fn plan(&self, shape: &[usize]) -> Result<Plan> {
        {
            let mut plans = self.plans.lock().unwrap();
            if let Some(i) = plans.iter().position(|(s, _)| s == shape) {
                let hit = plans.remove(i);
                let p = hit.1.clone();
                plans.push(hit);
                return Ok(p);
            }
        }
        let err = tract_err(&self.name);
        let m = self.model.clone().with_input_fact(0, f32::fact(shape).into()).map_err(&err)?;
        let p = m.into_optimized().map_err(&err)?.into_runnable().map_err(&err)?;
        let mut plans = self.plans.lock().unwrap();
        if plans.len() >= super::MAX_PLANS {
            plans.remove(0);
        }
        plans.push((shape.to_vec(), p.clone()));
        Ok(p)
    }
}

impl Runtime for Tract {
    fn run(&self, shape: &[usize], data: &[f32]) -> Result<(Vec<usize>, Vec<f32>)> {
        let err = tract_err("inference");
        let plan = self.plan(shape)?;
        let t = Tensor::from_shape(shape, data).map_err(&err)?;
        let out = plan.run(tvec!(t.into())).map_err(&err)?;
        let v = out[0].to_plain_array_view::<f32>().map_err(&err)?;
        Ok((v.shape().to_vec(), v.iter().copied().collect()))
    }

    fn cached(&self) -> usize {
        self.plans.lock().unwrap().len()
    }
}
